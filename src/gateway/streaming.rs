//! One authenticated turn per socket. The receive half stays live throughout
//! provider and tool work, so client cancellation drops the entire turn.

use super::{ApiChatBody, AppState, MAX_BODY_SIZE};
use crate::{
    agent::Agent,
    providers::streaming::{StreamingUnsupported, TurnEvent, TurnStream},
};
use axum::{
    extract::{
        ConnectInfo, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use futures_util::{SinkExt, StreamExt, stream::SplitSink};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{future::Future, net::SocketAddr, sync::Arc, time::Duration};
use tokio::{sync::Mutex, time::timeout};
use uuid::Uuid;

#[cfg(test)]
mod tests;

pub(super) const UNSUPPORTED: &str = "The selected provider does not support native chat streaming";
type TurnResult = Result<(String, String), &'static str>;

pub(super) async fn local(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    let pairing = state.pairing.clone();
    let key = super::client_key_from_request(Some(peer), &headers, state.trust_forwarded_headers);
    let authorized = move || super::request_is_authenticated(&pairing, peer, &headers);
    if !authorized() {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if !state.rate_limiter.allow_webhook(&key) {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    upgrade(ws, authorized, move |body, stream| async move {
        let id = body
            .session_id
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let _lane = state.session_lanes.acquire(&id).await;
        let skills = super::api::load_conversation_skills(&state, &id)
            .await
            .map_err(|_| "Conversation skill profile unavailable")?;
        let config = state.config.lock().clone();
        let agent =
            Agent::from_config_with_skill_scope(&config, Some(state.observer.clone()), skills)
                .map_err(|_| "Model provider unavailable")?;
        let response = agent
            .stream_turn(&id, &body.message, stream.as_ref())
            .await
            .map_err(|error| {
                if error.is::<StreamingUnsupported>() {
                    UNSUPPORTED
                } else {
                    "Chat request failed"
                }
            })?;
        Ok((response, id))
    })
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Message {
        content: String,
        thread_id: Option<String>,
    },
}

fn parse(message: &str) -> Result<ApiChatBody, &'static str> {
    let Request::Message { content, thread_id } =
        serde_json::from_str(message).map_err(|_| "Invalid chat request")?;
    let message = content.trim();
    if message.is_empty() || message.len() > 32 * 1024 {
        return Err("Message must be between 1 and 32768 bytes");
    }
    let thread_id = thread_id
        .map(|id| Uuid::parse_str(&id).map(|uuid| uuid.to_string()))
        .transpose()
        .map_err(|_| "Invalid thread ID")?;
    Ok(ApiChatBody {
        message: message.into(),
        session_id: thread_id,
        reasoning_effort: None,
    })
}

struct Writer {
    sender: SplitSink<WebSocket, Message>,
    seq: u64,
}

pub(super) struct Events {
    authorized: Box<dyn Fn() -> bool + Send + Sync>,
    writer: Mutex<Writer>,
}

impl Events {
    async fn send(&self, mut frame: Value) -> anyhow::Result<()> {
        let mut writer = self.writer.lock().await;
        frame["v"] = json!(1);
        frame["seq"] = json!(writer.seq);
        writer
            .sender
            .send(Message::Text(frame.to_string().into()))
            .await?;
        writer.seq += 1;
        Ok(())
    }

    async fn finish(&self, result: TurnResult) {
        let terminal = match result {
            Ok((response, thread_id)) if (self.authorized)() => {
                json!({"type":"done", "full_response":response, "thread_id":thread_id})
            }
            Ok(_) => json!({"type":"error", "message":"Session expired"}),
            Err(message) => json!({"type":"error", "message":message}),
        };
        let _ = self.send(terminal).await;
        let _ = self
            .writer
            .lock()
            .await
            .sender
            .send(Message::Close(None))
            .await;
    }
}

#[async_trait::async_trait]
impl TurnStream for Events {
    async fn emit(&self, event: TurnEvent<'_>) -> anyhow::Result<()> {
        anyhow::ensure!((self.authorized)(), "Session expired");
        self.send(match event {
            TurnEvent::Text(content) => json!({"type":"chunk","content":content}),
            TurnEvent::ToolCall { id, name } => {
                json!({"type":"tool_call","id":id.to_string(),"name":name})
            }
            TurnEvent::ToolResult { id, name, success } => json!({
                "type":"tool_result","id":id.to_string(),"name":name,
                "output": if success { "Completed" } else { "Failed" },
            }),
        })
        .await
    }
}

pub(super) fn upgrade<F, Fut>(
    ws: WebSocketUpgrade,
    authorized: impl Fn() -> bool + Send + Sync + 'static,
    turn: F,
) -> Response
where
    F: FnOnce(ApiChatBody, Arc<Events>) -> Fut + Send + 'static,
    Fut: Future<Output = TurnResult> + Send + 'static,
{
    ws.max_message_size(MAX_BODY_SIZE).max_frame_size(MAX_BODY_SIZE).on_upgrade(move |socket| async move {
        let (sender, mut receiver) = socket.split();
        let events = Arc::new(Events {
            authorized: Box::new(authorized),
            writer: Mutex::new(Writer { sender, seq: 0 }),
        });
        let next_message = async {
            loop {
                match receiver.next().await {
                    Some(Ok(Message::Text(text))) => return Some(parse(&text)),
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                    Some(Ok(Message::Binary(_))) => return Some(Err("Expected a text message")),
                    _ => return None,
                }
            }
        };
        let result = match timeout(Duration::from_secs(30), next_message).await {
            Ok(None) => return,
            Err(_) => Err("Timed out waiting for a chat message"),
            Ok(Some(Err(message))) => Err(message),
            Ok(Some(Ok(_))) if !(events.authorized)() => Err("Session expired"),
            Ok(Some(Ok(body))) => {
                let work = timeout(Duration::from_secs(120), turn(body, events.clone()));
                tokio::pin!(work);
                loop {
                    tokio::select! {
                        biased;
                        incoming = receiver.next() => match incoming {
                            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                            Some(Ok(Message::Text(_) | Message::Binary(_))) => break Err("Only one turn is allowed per connection"),
                            _ => return,
                        },
                        output = &mut work => break output.unwrap_or(Err("Chat request timed out")),
                    }
                }
            }
        };
        let _ = timeout(Duration::from_secs(5), events.finish(result)).await;
    })
}
