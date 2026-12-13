//! Per-turn streaming. No detached tasks or process-wide observer subscriptions:
//! dropping the caller's future closes the upstream HTTP body immediately.

use super::{ChatResponse, ToolCall};
use anyhow::{Result, bail, ensure};
use serde_json::Value;
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
#[error("The selected provider does not support native chat streaming")]
pub struct StreamingUnsupported;

/// Tool arguments, provider IDs and tool output never cross this boundary.
pub enum TurnEvent<'a> {
    Text(&'a str),
    ToolCall {
        id: Uuid,
        name: &'a str,
    },
    ToolResult {
        id: Uuid,
        name: &'a str,
        success: bool,
    },
}

#[async_trait::async_trait]
pub trait TurnStream: Send + Sync {
    async fn emit(&self, event: TurnEvent<'_>) -> Result<()>;
}

pub(super) enum Protocol {
    ChatCompletions,
    Responses,
}

/// The prompt-guided dispatcher still needs the original text. Hold back only
/// possible delimiters from the UI, including tags split across token boundaries.
#[derive(Default)]
struct DisplayFilter {
    pending: String,
    hidden_until: Option<&'static str>,
}

impl DisplayFilter {
    fn push(&mut self, delta: &str) -> String {
        const TAGS: [(&str, &str); 3] = [
            ("<plan>", "</plan>"),
            ("<tool_call>", "</tool_call>"),
            ("<tool_result", "</tool_result>"),
        ];
        self.pending.push_str(delta);
        let mut text = self.pending.as_str();
        let mut visible = String::new();
        while !text.is_empty() {
            if let Some(end) = self.hidden_until {
                if let Some((_, tail)) = text.split_once(end) {
                    self.hidden_until = None;
                    text = tail;
                    continue;
                }
                text = text
                    .rfind('<')
                    .map(|index| &text[index..])
                    .filter(|tail| end.starts_with(tail))
                    .unwrap_or("");
                break;
            }
            let Some(index) = text.find('<') else {
                visible.push_str(text);
                text = "";
                break;
            };
            visible.push_str(&text[..index]);
            text = &text[index..];
            if let Some((open, close)) = TAGS.iter().find(|(open, _)| text.starts_with(open)) {
                self.hidden_until = Some(close);
                text = &text[open.len()..];
            } else if TAGS.iter().any(|(open, _)| open.starts_with(text)) {
                break;
            } else {
                visible.push('<');
                text = &text[1..];
            }
        }
        self.pending.drain(..self.pending.len() - text.len());
        visible
    }
}

pub(crate) fn display_text(text: &str) -> String {
    let mut filter = DisplayFilter::default();
    let mut visible = filter.push(text);
    if filter.hidden_until.is_none() {
        visible.push_str(&filter.pending);
    }
    visible
}

#[derive(Default)]
struct Reply {
    text: String,
    filter: DisplayFilter,
    calls: BTreeMap<u64, ToolCall>,
    finished_tools: bool,
}

impl Reply {
    async fn event(
        &mut self,
        protocol: &Protocol,
        data: &str,
        stream: &dyn TurnStream,
    ) -> Result<bool> {
        if data.trim() == "[DONE]" {
            return Ok(true);
        }
        let json: Value = serde_json::from_str(data)?;
        ensure!(json.get("error").is_none(), "Upstream stream error");
        let delta = match protocol {
            Protocol::Responses => match json["type"].as_str() {
                Some("response.completed") => return Ok(true),
                Some("error" | "response.failed" | "response.incomplete") => {
                    bail!("Incomplete provider response")
                }
                Some("response.output_text.delta") => json["delta"].as_str(),
                _ => None, // Never forward reasoning, encrypted context, or event metadata.
            },
            Protocol::ChatCompletions => {
                let Some(choice) = json["choices"]
                    .as_array()
                    .and_then(|choices| choices.first())
                else {
                    return Ok(false); // Usage-only events.
                };
                match choice["finish_reason"].as_str() {
                    Some("tool_calls") => self.finished_tools = true,
                    Some("stop") | None => {}
                    _ => bail!("Incomplete provider response"),
                }
                let delta = &choice["delta"];
                if let Some(calls) = delta["tool_calls"].as_array() {
                    for fragment in calls {
                        let index = fragment["index"]
                            .as_u64()
                            .ok_or_else(|| anyhow::anyhow!("Missing tool index"))?;
                        ensure!(index < 128, "Too many tool calls");
                        let call = self.calls.entry(index).or_insert_with(|| ToolCall {
                            id: String::new(),
                            name: String::new(),
                            arguments: String::new(),
                        });
                        if let Some(id) = fragment["id"].as_str() {
                            call.id.push_str(id);
                        }
                        let function = &fragment["function"];
                        if let Some(name) = function["name"].as_str() {
                            call.name.push_str(name);
                        }
                        if let Some(args) = function["arguments"].as_str() {
                            call.arguments.push_str(args);
                        }
                    }
                }
                delta["content"].as_str()
            }
        };
        if let Some(delta) = delta {
            self.text.push_str(delta);
            let visible = self.filter.push(delta);
            if !visible.is_empty() {
                stream.emit(TurnEvent::Text(&visible)).await?;
            }
        }
        Ok(false)
    }

    async fn finish(self, stream: &dyn TurnStream) -> Result<ChatResponse> {
        ensure!(
            self.finished_tools == !self.calls.is_empty(),
            "Incomplete tool call"
        );
        for call in self.calls.values() {
            ensure!(
                !call.id.is_empty()
                    && !call.name.is_empty()
                    && serde_json::from_str::<Value>(&call.arguments)?.is_object(),
                "Invalid native tool call"
            );
        }
        ensure!(
            !self.text.is_empty() || !self.calls.is_empty(),
            "No streaming response"
        );
        if self.filter.hidden_until.is_none() && !self.filter.pending.is_empty() {
            stream.emit(TurnEvent::Text(&self.filter.pending)).await?;
        }
        Ok(ChatResponse {
            text: (!self.text.is_empty()).then_some(self.text),
            tool_calls: self.calls.into_values().collect(),
            reasoning_content: None,
            usage: None,
        })
    }
}

/// Accumulate bytes up to SSE line boundaries, not HTTP chunk boundaries.
/// A transport EOF without the provider's completion marker is a failed turn.
pub(super) async fn decode(
    mut response: reqwest::Response,
    protocol: Protocol,
    stream: &dyn TurnStream,
) -> Result<ChatResponse> {
    let mut reply = Reply::default();
    let mut line = Vec::new();
    let mut data = String::new();
    let mut bytes = 0;
    while let Some(chunk) = response.chunk().await? {
        bytes += chunk.len();
        ensure!(bytes <= 8 * 1024 * 1024, "Provider stream too large");
        for byte in chunk {
            if byte != b'\n' {
                line.push(byte);
                continue;
            }
            let field = std::str::from_utf8(&line)?.trim_end_matches('\r');
            if field.is_empty() && !data.is_empty() {
                if reply.event(&protocol, &data, stream).await? {
                    return reply.finish(stream).await;
                }
                data.clear();
            } else if let Some(value) = field.strip_prefix("data:") {
                if !data.is_empty() {
                    data.push('\n');
                }
                data.push_str(value.strip_prefix(' ').unwrap_or(value));
            }
            line.clear();
        }
    }
    bail!("Provider stream ended without completion")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_blocks_never_leak_across_delta_boundaries() {
        let raw = "Hello <plan>secret</plan><tool_call>data</tool_call>🦉<tool_result status=\"ok\">private</tool_result>!<plan>unfinished";
        for (index, _) in raw.char_indices() {
            let mut filter = DisplayFilter::default();
            let mut shown = filter.push(&raw[..index]);
            shown.push_str(&filter.push(&raw[index..]));
            assert_eq!(shown, "Hello 🦉!");
        }
        assert_eq!(display_text("1 < 2 <"), "1 < 2 <");
    }
}
