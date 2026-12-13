//! Employee enrollment and text chat API for the shared daemon.

use super::auth::{AuthLoginRequest, extract_request_token};
use crate::{
    auth::codex_setup::CodexOAuthSetup,
    config::Config,
    security::{employee_sessions::EmployeeSessions, owner_access::OwnerAccess},
};
use axum::{
    Json, Router,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};
use std::sync::Arc;

mod chat;
mod codex;
mod openai_api;
mod owner;

#[derive(Clone)]
struct SharedState {
    sessions: Arc<EmployeeSessions>,
    owner_access: Arc<OwnerAccess>,
    config: Arc<parking_lot::Mutex<Config>>,
    config_update_lock: Arc<tokio::sync::Mutex<()>>,
    codex_setup: Arc<CodexOAuthSetup>,
    chat: Arc<chat::SharedChat>,
}

const HEALTH: &str = "/health";
const OPENAPI: &str = "/api/openapi.json";
const LOGIN: &str = "/api/auth/login";
const SESSION: &str = "/api/auth/session";
const STATUS: &str = "/api/status";
const LOGOUT: &str = "/api/auth/logout";
const OWNER_EXCHANGE: &str = "/api/auth/owner/exchange";
const OWNER_SESSION: &str = "/api/auth/owner/session";
const OWNER_LOGOUT: &str = "/api/auth/owner/logout";
const PROVIDERS: &str = "/api/providers";
const OPENAI_API_CREDENTIAL: &str = "/api/providers/openai-api/credential";
const OPENAI_API_CREDENTIAL_VERIFY: &str = "/api/providers/openai-api/credential/verify";
const CODEX_OAUTH: &str = "/api/providers/openai-codex/oauth";
const CODEX_FLOW: &str = "/api/providers/openai-codex/oauth/{id}";
const CODEX_MODELS: &str = "/api/providers/openai-codex/models";
const CODEX_MODEL: &str = "/api/providers/openai-codex/model";
const CHAT: &str = "/api/chat";
const STREAM: &str = "/ws/chat/stream";
const HISTORY: &str = "/api/history";
const THREAD: &str = "/api/session/{thread_id}";

pub(crate) fn router(
    sessions: Arc<EmployeeSessions>,
    owner_access: Arc<OwnerAccess>,
    config: Config,
) -> Router {
    let config = Arc::new(parking_lot::Mutex::new(config));
    let workspaces = config
        .lock()
        .config_path
        .with_file_name("employee-sessions")
        .join("workspaces");
    let state = SharedState {
        sessions,
        owner_access,
        chat: Arc::new(chat::SharedChat::new(config.clone(), workspaces)),
        config,
        config_update_lock: Arc::new(tokio::sync::Mutex::new(())),
        codex_setup: Arc::new(CodexOAuthSetup::new()),
    };
    Router::new()
        .route(
            HEALTH,
            get(|| async {
                Json(json!({
                    "status": "ok", "pairing_required": true, "mode": "shared-chat"
                }))
            }),
        )
        .route(OPENAPI, get(|| async { Json(openapi()) }))
        .route(LOGIN, post(login))
        .route(SESSION, get(session))
        .route(STATUS, get(session))
        .route(LOGOUT, post(logout))
        .route(OWNER_EXCHANGE, post(owner::exchange))
        .route(OWNER_SESSION, get(owner::session))
        .route(OWNER_LOGOUT, post(owner::logout))
        .route(PROVIDERS, get(owner::providers))
        .route(
            OPENAI_API_CREDENTIAL,
            get(openai_api::get)
                .put(openai_api::put)
                .delete(openai_api::delete),
        )
        .route(OPENAI_API_CREDENTIAL_VERIFY, post(openai_api::verify))
        .route(CODEX_OAUTH, post(codex::start))
        .route(CODEX_FLOW, get(codex::inspect).delete(codex::cancel))
        .route(CODEX_MODELS, get(codex::models))
        .route(CODEX_MODEL, post(codex::apply_model))
        .route(CHAT, post(chat::send))
        .route(STREAM, get(chat::stream))
        .route(HISTORY, get(chat::history))
        .route(THREAD, get(chat::thread))
        .layer(middleware::from_fn(no_store))
        .with_state(state)
}

async fn no_store(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn openapi() -> Value {
    let mut document = super::openapi::openapi_document();
    if let Some(paths) = document["paths"].as_object_mut() {
        paths.retain(|path, _| {
            [
                HEALTH,
                OPENAPI,
                LOGIN,
                SESSION,
                STATUS,
                LOGOUT,
                OWNER_EXCHANGE,
                OWNER_SESSION,
                OWNER_LOGOUT,
                PROVIDERS,
                OPENAI_API_CREDENTIAL,
                OPENAI_API_CREDENTIAL_VERIFY,
                CODEX_OAUTH,
                CODEX_FLOW,
                CODEX_MODELS,
                CODEX_MODEL,
                CHAT,
                STREAM,
                HISTORY,
                THREAD,
            ]
            .contains(&path.as_str())
        });
        paths[LOGIN]["post"]["summary"] = json!("Redeem a host-issued employee invitation");
        paths[LOGIN]["post"]["security"] = json!([{ "pairingCode": [] }]);
        paths[STATUS]["get"]["summary"] = json!("Inspect authentication on the shared gateway");
        paths[STATUS]["get"]["responses"] = paths[SESSION]["get"]["responses"].clone();
        paths[STREAM]["get"]["summary"] =
            json!("Stream one text-only turn in an employee-owned conversation");
        paths[STREAM]["get"]["description"] = json!(
            "Requires an employee session. Send one message with an optional existing employee-owned thread UUID. No tools are available. Closing the connection cancels the turn. No replay."
        );
        let chat = &mut paths[CHAT]["post"];
        chat["summary"] = json!("Send a text-only turn in an employee-owned conversation");
        chat["responses"]["409"] =
            json!({ "description": "A turn is already running on this thread" });
        chat["responses"]["429"] = json!({ "description": "Employee chat quota exceeded" });
        chat["responses"]["502"] = json!({ "description": "Model request failed" });
        chat["responses"]["503"] = json!({ "description": "Host's model provider is unavailable" });
        chat["responses"]["504"] = json!({ "description": "Model request timed out" });
        paths[HISTORY]["get"]["summary"] = json!("List the paired employee's conversations");
        paths[THREAD]["get"]["summary"] = json!("Read a conversation owned by the paired employee");
        for (path, method) in [
            (OPENAI_API_CREDENTIAL, "get"),
            (OPENAI_API_CREDENTIAL, "put"),
            (OPENAI_API_CREDENTIAL, "delete"),
            (OPENAI_API_CREDENTIAL_VERIFY, "post"),
            (CODEX_OAUTH, "post"),
            (CODEX_FLOW, "get"),
            (CODEX_FLOW, "delete"),
            (CODEX_MODELS, "get"),
            (CODEX_MODEL, "post"),
            (OWNER_SESSION, "get"),
            (OWNER_LOGOUT, "post"),
        ] {
            paths[path][method]["security"] = json!([{ "ownerBearerAuth": [] }]);
        }
    }
    let schemas = &mut document["components"]["schemas"];
    if let Some(frames) = schemas["ChatStreamFrame"]["oneOf"].as_array_mut() {
        frames.retain(|frame| {
            !matches!(
                frame["properties"]["type"]["const"].as_str(),
                Some("tool_call" | "tool_result")
            )
        });
    }
    for name in ["LoginResponse", "SessionResponse"] {
        if let Some(required) = schemas[name]["required"].as_array_mut() {
            required.push(json!("employee_id"));
        }
    }
    document
}

async fn login(
    State(SharedState { sessions, .. }): State<SharedState>,
    headers: HeaderMap,
    body: Option<Json<AuthLoginRequest>>,
) -> Response {
    let Some(code) = headers
        .get("X-Pairing-Code")
        .and_then(|value| value.to_str().ok())
    else {
        return invalid_invitation();
    };
    let req = body.map(|Json(value)| value).unwrap_or_default();
    let client = req.client.as_deref().unwrap_or("client");
    match sessions.redeem(code, client, req.ttl_secs.unwrap_or(86_400)) {
        Ok(Some((token, session))) => {
            let mut headers = HeaderMap::new();
            if let Ok(cookie) = HeaderValue::from_str(&format!(
                "owly_session={token}; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age={}",
                session.ttl_secs
            )) {
                headers.insert(header::SET_COOKIE, cookie);
            }
            (
                StatusCode::OK,
                headers,
                Json(json!({
                    "paired": true,
                    "token": token,
                    "employee_id": session.employee_id,
                    "expires_at": session.expires_at,
                    "ttl_secs": session.ttl_secs,
                    "client": session.client,
                })),
            )
                .into_response()
        }
        Ok(None) => invalid_invitation(),
        Err(error) => storage_error(error),
    }
}

async fn session(
    State(SharedState { sessions, .. }): State<SharedState>,
    headers: HeaderMap,
) -> Response {
    if let Some(token) = extract_request_token(&headers) {
        match sessions.inspect(token) {
            Ok(Some(session)) => {
                return Json(json!({
                    "authenticated": true,
                    "employee_id": session.employee_id,
                    "expires_at": session.expires_at,
                    "ttl_secs": session.ttl_secs,
                    "client": session.client,
                }))
                .into_response();
            }
            Ok(None) => {}
            Err(error) => return storage_error(error),
        }
    }
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "authenticated": false })),
    )
        .into_response()
}

async fn logout(
    State(SharedState { sessions, .. }): State<SharedState>,
    headers: HeaderMap,
) -> Response {
    let revoked = match extract_request_token(&headers) {
        Some(token) => match sessions.logout(token) {
            Ok(revoked) => revoked,
            Err(error) => return storage_error(error),
        },
        None => false,
    };
    let clear_cookie = HeaderValue::from_static(
        "owly_session=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0",
    );
    (
        [(header::SET_COOKIE, clear_cookie)],
        Json(json!({ "logged_out": true, "revoked": revoked })),
    )
        .into_response()
}

fn invalid_invitation() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "a valid employee invitation is required" })),
    )
        .into_response()
}

fn storage_error(error: anyhow::Error) -> Response {
    tracing::error!(%error, "employee session store unavailable");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "error": "employee session store unavailable" })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_openapi_publishes_owner_scoped_codex_routes_only() {
        let document = openapi();
        let paths = document["paths"].as_object().unwrap();
        let owner_security = json!([{ "ownerBearerAuth": [] }]);

        assert!(paths.contains_key(OWNER_EXCHANGE));
        assert_eq!(paths[OWNER_EXCHANGE]["post"]["security"], json!([]));
        assert_eq!(paths[OWNER_SESSION]["get"]["security"], owner_security);
        assert_eq!(paths[OWNER_LOGOUT]["post"]["security"], owner_security);
        assert_eq!(
            paths[OPENAI_API_CREDENTIAL]["get"]["security"],
            owner_security
        );
        assert_eq!(
            paths[OPENAI_API_CREDENTIAL]["put"]["security"],
            owner_security
        );
        assert_eq!(
            paths[OPENAI_API_CREDENTIAL]["delete"]["security"],
            owner_security
        );
        assert_eq!(
            paths[OPENAI_API_CREDENTIAL_VERIFY]["post"]["security"],
            owner_security
        );
        assert_eq!(paths[CODEX_OAUTH]["post"]["security"], owner_security);
        assert_eq!(paths[CODEX_FLOW]["get"]["security"], owner_security);
        assert_eq!(paths[CODEX_FLOW]["delete"]["security"], owner_security);
        assert_eq!(paths[CODEX_MODELS]["get"]["security"], owner_security);
        assert_eq!(paths[CODEX_MODEL]["post"]["security"], owner_security);
        assert!(!paths.contains_key("/api/config"));
        assert!(!paths.contains_key("/api/providers/openai-codex/oauth/legacy"));
    }
}
