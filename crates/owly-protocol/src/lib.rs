//! Shared HTTP/WebSocket protocol DTOs and remote client config for `owlyd` and `owly-cli`.
//!
//! This crate intentionally carries zero dependency on the root `owly` runtime crate so thin
//! remote clients (`owly-cli`) and the headless daemon (`owlyd`) share a single serializable wire
//! contract without pulling in model providers, channels, or storage engines.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Default loopback base URL exposed by a local `owlyd` gateway.
pub const DEFAULT_GATEWAY_URL: &str = "http://127.0.0.1:42617";

/// Persistent remote client connection profile stored at `~/.owly/client.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientConfig {
    /// Gateway base URL (e.g., `http://127.0.0.1:42617` or an HTTPS remote URL).
    pub base_url: String,
    /// Optional bearer token minted by `/api/auth/login` or `/pair`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// Human-readable client label reported during session pairing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_name: Option<String>,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_GATEWAY_URL.to_string(),
            token: None,
            client_name: Some("owly-cli".to_string()),
        }
    }
}

impl ClientConfig {
    /// Return the default `~/.owly/client.toml` path when `HOME` is set.
    pub fn default_path() -> Option<PathBuf> {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".owly").join("client.toml"))
    }

    /// Load a client configuration from `path`, returning [`ClientConfig::default`] if absent.
    pub fn load_from(path: &Path) -> Result<Self, String> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
        toml::from_str(&raw).map_err(|e| format!("invalid {}: {e}", path.display()))
    }

    /// Atomically persist the client configuration to `path` via a sibling temporary file.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let directory = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(directory)
            .map_err(|e| format!("failed to create {}: {e}", directory.display()))?;
        let encoded = toml::to_string_pretty(self).map_err(|e| format!("serialize error: {e}"))?;
        let mut file = tempfile::NamedTempFile::new_in(directory)
            .map_err(|e| format!("failed to stage {}: {e}", path.display()))?;
        file.write_all(encoded.as_bytes())
            .and_then(|()| file.as_file().sync_all())
            .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
        file.persist(path)
            .map_err(|e| format!("failed to replace {}: {e}", path.display()))?;
        Ok(())
    }
}

/// Request payload for `POST /api/auth/login`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LoginRequest {
    /// Optional client label recorded with the issued session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    /// Requested session lifetime in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl_secs: Option<u64>,
}

/// Response payload returned by `POST /api/auth/login`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LoginResponse {
    /// Whether device pairing succeeded.
    pub paired: bool,
    /// Issued bearer token for subsequent authenticated requests.
    pub token: String,
    /// Optional RFC 3339 expiration timestamp.
    #[serde(default)]
    pub expires_at: Option<String>,
    /// Effective token lifetime in seconds.
    #[serde(default)]
    pub ttl_secs: Option<u64>,
    /// Client label associated with the session.
    #[serde(default)]
    pub client: Option<String>,
}

/// Response payload returned by `POST /pair`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PairResponse {
    /// Whether the pairing code was accepted.
    #[serde(default)]
    pub paired: bool,
    /// Optional bearer token issued for the paired client.
    #[serde(default)]
    pub token: Option<String>,
}

/// Request payload for `POST /api/chat`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatRequest {
    /// User prompt message to send to the agent.
    pub message: String,
    /// Optional conversation thread identifier (`session_id` / `thread_id`).
    #[serde(
        default,
        rename = "session_id",
        alias = "thread_id",
        skip_serializing_if = "Option::is_none"
    )]
    pub thread_id: Option<String>,
}

/// Response payload returned by `POST /api/chat`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatResponse {
    /// Assistant response text (canonical field).
    #[serde(default)]
    pub response: Option<String>,
    /// Legacy alias for assistant reply text.
    #[serde(default)]
    pub reply: Option<String>,
    /// Active conversation thread identifier.
    #[serde(default)]
    pub thread_id: Option<String>,
}

/// Request payload for `POST /api/memory`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryStoreRequest {
    /// Unique key identifying the memory entry.
    pub key: String,
    /// Memory content text to persist.
    pub content: String,
    /// Optional memory category label (for example `core`, `daily`, or `conversation`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
}

/// Request payload for `POST /api/cron`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CronAddRequest {
    /// Optional human-readable name for the scheduled job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Cron schedule expression.
    pub schedule: String,
    /// Command or prompt executed when the schedule triggers.
    pub command: String,
    /// Optional IANA timezone override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
}

/// Client-to-server WebSocket frame sent over `/ws/chat`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsClientFrame {
    /// Submit a chat message turn.
    Message {
        /// Prompt content from the user.
        content: String,
    },
}

/// Server-to-client WebSocket frame streamed over `/ws/chat`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WsServerFrame {
    /// Incremental assistant text token chunk.
    Chunk {
        /// Text delta appended to the active response.
        #[serde(default)]
        content: String,
    },
    /// Notification that the agent invoked a tool.
    ToolCall {
        /// Registered tool name.
        #[serde(default)]
        name: String,
        /// JSON arguments passed to the tool.
        #[serde(default)]
        args: serde_json::Value,
    },
    /// Tool execution output returned to the agent loop.
    ToolResult {
        /// Registered tool name.
        #[serde(default)]
        name: String,
        /// Tool output summary text.
        #[serde(default)]
        output: String,
    },
    /// Final event signaling turn completion.
    Done {
        /// Complete assistant response text when available.
        #[serde(default)]
        full_response: Option<String>,
    },
    /// Recoverable error emitted during turn execution.
    Error {
        /// Human-readable error message.
        #[serde(default)]
        message: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_config_roundtrip() {
        let dir = std::env::temp_dir().join(format!("owly-proto-test-{}", std::process::id()));
        let path = dir.join("client.toml");
        let cfg = ClientConfig {
            base_url: "https://owly.example.ts.net".to_string(),
            token: Some("owly_test_token".to_string()),
            client_name: Some("laptop".to_string()),
        };
        cfg.save_to(&path).expect("save client config");
        let loaded = ClientConfig::load_from(&path).expect("load client config");
        assert_eq!(loaded, cfg);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ws_frames_roundtrip() {
        let out = serde_json::to_string(&WsClientFrame::Message {
            content: "hello".into(),
        })
        .unwrap();
        assert_eq!(out, r#"{"type":"message","content":"hello"}"#);

        let chunk: WsServerFrame =
            serde_json::from_str(r#"{"type":"chunk","content":"Hi!"}"#).unwrap();
        assert!(matches!(chunk, WsServerFrame::Chunk { content } if content == "Hi!"));
    }
}

#[cfg(all(test, unix))]
mod credential_file_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn replacing_client_credentials_uses_a_new_private_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("client.toml");
        let prior = root.path().join("previous.toml");
        std::fs::write(&path, "previous").unwrap();
        std::fs::hard_link(&path, &prior).unwrap();

        let config = ClientConfig {
            token: Some("fixture-token".to_owned()),
            ..ClientConfig::default()
        };
        let result = config.save_to(&path);
        let previous_contents = std::fs::read_to_string(&prior).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let saved = ClientConfig::load_from(&path);

        result.unwrap();
        assert_eq!(previous_contents, "previous");
        assert_eq!(mode, 0o600);
        assert_eq!(saved.unwrap(), config);
    }
}
