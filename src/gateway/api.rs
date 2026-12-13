//! REST API handlers for desktop and programmatic clients.
//!
//! `/api/*` routes require a paired bearer token or trusted local UI access.

use super::AppState;
use axum::{
    extract::{ConnectInfo, Path, Query, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Json, Response},
};
use serde::Deserialize;
use std::net::SocketAddr;
use std::path::Path as FsPath;

const MASKED_SECRET: &str = "***MASKED***";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenAiApiCredentialRequest {
    api_key: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfigUpdateRequest {
    #[serde(default)]
    api_url: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default)]
    clear_api_key: Option<bool>,
    #[serde(default)]
    set_as_default: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderTestRequest {
    provider_id: String,
    #[serde(default)]
    api_url: Option<String>,
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default)]
    model: Option<String>,
}

#[derive(Debug, serde::Serialize, PartialEq, Eq)]
pub struct ProviderTestResult {
    ok: bool,
    status: &'static str,
    provider_id: String,
    endpoint: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    http_status: Option<u16>,
    latency_ms: u64,
    model_count: usize,
    sample_models: Vec<String>,
    message: String,
}

/// GET /api/providers/openai-api/credential — inspect credential source without returning it.
pub async fn handle_openai_api_credential_get(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = require_auth(&state, &headers, peer_addr) {
        return response.into_response();
    }
    let config = state.config.lock().clone();
    Json(super::openai_api::status(&config)).into_response()
}

/// PUT /api/providers/openai-api/credential — save an API key without changing provider choice.
pub async fn handle_openai_api_credential_put(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<OpenAiApiCredentialRequest>, JsonRejection>,
) -> Response {
    if let Err(response) = require_auth(&state, &headers, peer_addr) {
        return response.into_response();
    }
    let Json(request) = match body {
        Ok(request) if !request.api_key.trim().is_empty() => request,
        _ => return credential_error(StatusCode::BAD_REQUEST, "A non-empty API key is required"),
    };
    match super::openai_api::set_key(
        &state.config,
        &state.config_update_lock,
        Some(request.api_key),
    )
    .await
    {
        Ok((status, changed)) => Json(serde_json::json!({
            "configured": status.configured,
            "source": status.source,
            "selected": status.selected,
            "stored": status.stored,
            "restart_required": changed,
        }))
        .into_response(),
        Err(error) => {
            tracing::error!(%error, "failed to save OpenAI API credential");
            credential_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unable to save OpenAI API credential",
            )
        }
    }
}

/// DELETE /api/providers/openai-api/credential — remove the key stored in Owly config.
pub async fn handle_openai_api_credential_delete(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = require_auth(&state, &headers, peer_addr) {
        return response.into_response();
    }
    match super::openai_api::set_key(&state.config, &state.config_update_lock, None).await {
        Ok((status, changed)) => Json(serde_json::json!({
            "configured": status.configured,
            "source": status.source,
            "selected": status.selected,
            "stored": status.stored,
            "restart_required": changed,
        }))
        .into_response(),
        Err(error) => {
            tracing::error!(%error, "failed to remove OpenAI API credential");
            credential_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Unable to remove OpenAI API credential",
            )
        }
    }
}

/// POST /api/providers/openai-api/credential/verify — explicitly verify the configured key.
pub async fn handle_openai_api_credential_verify(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = require_auth(&state, &headers, peer_addr) {
        return response.into_response();
    }
    let config = state.config.lock().clone();
    Json(super::openai_api::verify(&config).await).into_response()
}

fn credential_error(status: StatusCode, message: &str) -> Response {
    (status, Json(serde_json::json!({ "error": message }))).into_response()
}

fn normalize_configurable_provider_id(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "openrouter" => Some("openrouter"),
        "gemini" | "google" | "google-gemini" | "vertex" | "vertex-ai" => Some("gemini"),
        "compatible" | "custom" | "local" | "openai-compatible" => Some("compatible"),
        _ => None,
    }
}

fn normalize_probe_provider_id(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "openai" | "openai-api" => Some("openai-api"),
        other => normalize_configurable_provider_id(other),
    }
}

fn validate_http_url(raw: &str) -> Result<String, &'static str> {
    let trimmed = raw.trim();
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| "Endpoint URL must be a valid URL")?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return Err("Endpoint URL must start with http:// or https://"),
    }
    if parsed.host_str().is_none() {
        return Err("Endpoint URL must include a host");
    }
    Ok(trimmed.trim_end_matches('/').to_string())
}

fn default_endpoint_for_provider(provider_id: &str) -> &'static str {
    match provider_id {
        "openrouter" => crate::providers::catalog::OPENROUTER_DEFAULT_ENDPOINT,
        "gemini" => crate::providers::catalog::GEMINI_DEFAULT_ENDPOINT,
        "compatible" => crate::providers::catalog::COMPATIBLE_DEFAULT_ENDPOINT,
        _ => "https://api.openai.com/v1",
    }
}

fn provider_env_key(provider_id: &str) -> Option<String> {
    let vars: &[&str] = match provider_id {
        "openrouter" => &["OPENROUTER_API_KEY"],
        "gemini" => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        "openai-api" => &["OPENAI_API_KEY"],
        _ => &[],
    };
    for name in vars {
        if let Ok(value) = crate::environment::var(name) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn extract_probe_models(body: &serde_json::Value) -> Vec<String> {
    let mut models = Vec::new();
    if let Some(items) = body.get("data").and_then(serde_json::Value::as_array) {
        for item in items {
            if let Some(id) = item.get("id").and_then(serde_json::Value::as_str) {
                if !id.trim().is_empty() {
                    models.push(id.trim().to_string());
                }
            }
            if models.len() >= 25 {
                break;
            }
        }
    } else if let Some(items) = body.get("models").and_then(serde_json::Value::as_array) {
        for item in items {
            if let Some(name) = item.get("name").and_then(serde_json::Value::as_str) {
                let cleaned = name.trim().strip_prefix("models/").unwrap_or(name.trim());
                if !cleaned.is_empty() {
                    models.push(cleaned.to_string());
                }
            }
            if models.len() >= 25 {
                break;
            }
        }
    }
    models
}

async fn probe_provider_endpoint(
    provider_id: &str,
    endpoint: &str,
    api_key: Option<&str>,
) -> ProviderTestResult {
    let started = std::time::Instant::now();
    let normalized = match validate_http_url(endpoint) {
        Ok(url) => url,
        Err(message) => {
            return ProviderTestResult {
                ok: false,
                status: "invalid_url",
                provider_id: provider_id.to_string(),
                endpoint: endpoint.trim().to_string(),
                http_status: None,
                latency_ms: 0,
                model_count: 0,
                sample_models: Vec::new(),
                message: message.to_string(),
            };
        }
    };

    let Ok(client) = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(3))
        .timeout(std::time::Duration::from_secs(6))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    else {
        return ProviderTestResult {
            ok: false,
            status: "unreachable",
            provider_id: provider_id.to_string(),
            endpoint: normalized,
            http_status: None,
            latency_ms: started.elapsed().as_millis() as u64,
            model_count: 0,
            sample_models: Vec::new(),
            message: "Unable to initialize HTTP probe client".to_string(),
        };
    };

    let is_native_gemini = provider_id == "gemini"
        && normalized.contains("generativelanguage.googleapis.com")
        && !normalized.ends_with("/openai")
        && !normalized.contains("/endpoints/openapi");

    let probe_url = if normalized.ends_with("/models") {
        normalized.clone()
    } else {
        format!("{normalized}/models")
    };

    let mut request = client
        .get(&probe_url)
        .header(header::ACCEPT, "application/json");
    if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        if is_native_gemini {
            request = request.header("x-goog-api-key", key);
        } else {
            request = request.header(header::AUTHORIZATION, format!("Bearer {key}"));
        }
    }

    match request.send().await {
        Ok(response) => {
            let status_code = response.status();
            let http_status = Some(status_code.as_u16());
            let latency_ms = started.elapsed().as_millis() as u64;

            if status_code.is_success() {
                let sample_models = response
                    .json::<serde_json::Value>()
                    .await
                    .ok()
                    .map(|value| extract_probe_models(&value))
                    .unwrap_or_default();
                let model_count = sample_models.len();
                let message = if model_count > 0 {
                    format!("Connected and listed {model_count} model(s).")
                } else {
                    "Connected to provider endpoint successfully.".to_string()
                };
                ProviderTestResult {
                    ok: true,
                    status: "reachable",
                    provider_id: provider_id.to_string(),
                    endpoint: normalized,
                    http_status,
                    latency_ms,
                    model_count,
                    sample_models,
                    message,
                }
            } else if status_code == StatusCode::UNAUTHORIZED {
                ProviderTestResult {
                    ok: false,
                    status: "unauthorized",
                    provider_id: provider_id.to_string(),
                    endpoint: normalized,
                    http_status,
                    latency_ms,
                    model_count: 0,
                    sample_models: Vec::new(),
                    message: "Endpoint reached, but the API key was rejected (HTTP 401)."
                        .to_string(),
                }
            } else if status_code == StatusCode::FORBIDDEN {
                ProviderTestResult {
                    ok: false,
                    status: "forbidden",
                    provider_id: provider_id.to_string(),
                    endpoint: normalized,
                    http_status,
                    latency_ms,
                    model_count: 0,
                    sample_models: Vec::new(),
                    message: "Endpoint reached, but credentials lack permission to list models (HTTP 403)."
                        .to_string(),
                }
            } else if status_code == StatusCode::NOT_FOUND {
                ProviderTestResult {
                    ok: false,
                    status: "not_found",
                    provider_id: provider_id.to_string(),
                    endpoint: normalized,
                    http_status,
                    latency_ms,
                    model_count: 0,
                    sample_models: Vec::new(),
                    message: "Server responded with HTTP 404 on /models. Check that the base URL includes /v1 (or /v1beta for Gemini)."
                        .to_string(),
                }
            } else {
                ProviderTestResult {
                    ok: false,
                    status: "unreachable",
                    provider_id: provider_id.to_string(),
                    endpoint: normalized,
                    http_status,
                    latency_ms,
                    model_count: 0,
                    sample_models: Vec::new(),
                    message: format!("Endpoint returned HTTP {}.", status_code.as_u16()),
                }
            }
        }
        Err(error) => {
            let latency_ms = started.elapsed().as_millis() as u64;
            let message = if error.is_timeout() {
                "Timed out waiting for the endpoint to respond.".to_string()
            } else if error.is_connect() {
                "Could not connect to the endpoint. Verify the server is running and the URL/port is correct."
                    .to_string()
            } else {
                "Endpoint probe failed before receiving an HTTP response.".to_string()
            };
            ProviderTestResult {
                ok: false,
                status: "unreachable",
                provider_id: provider_id.to_string(),
                endpoint: normalized,
                http_status: None,
                latency_ms,
                model_count: 0,
                sample_models: Vec::new(),
                message,
            }
        }
    }
}

/// PUT /api/providers/{provider_id}/config — configure OpenRouter, Gemini/Vertex AI, or Local/Custom endpoint.
pub async fn handle_provider_config_put(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(provider_id): Path<String>,
    body: Result<Json<ProviderConfigUpdateRequest>, JsonRejection>,
) -> Response {
    if let Err(response) = require_auth(&state, &headers, peer_addr) {
        return response.into_response();
    }

    let Some(canonical_id) = normalize_configurable_provider_id(&provider_id) else {
        return credential_error(
            StatusCode::NOT_FOUND,
            "Provider does not support generic endpoint configuration (supported: openrouter, gemini, compatible)",
        );
    };

    let Json(request) = match body {
        Ok(request) => request,
        Err(_) => {
            return credential_error(
                StatusCode::BAD_REQUEST,
                "Invalid JSON body for provider configuration",
            );
        }
    };

    let validated_url = match request.api_url.as_deref().map(str::trim) {
        Some("") => Some(String::new()),
        Some(url) => match validate_http_url(url) {
            Ok(normalized) => Some(normalized),
            Err(message) => return credential_error(StatusCode::BAD_REQUEST, message),
        },
        None => None,
    };

    let _config_write = state.config_update_lock.lock().await;
    let current = state.config.lock().clone();
    let mut updated = current.clone();

    let current_canonical = current
        .default_provider
        .as_deref()
        .map(str::trim)
        .map(crate::providers::canonical_provider_name)
        .unwrap_or("");
    let switching_provider = current_canonical != canonical_id;

    if request.set_as_default.unwrap_or(true) {
        updated.default_provider = Some(canonical_id.to_string());
    }

    match validated_url {
        Some(url) if url.is_empty() => {
            updated.api_url = if canonical_id == "openrouter" {
                Some(crate::providers::catalog::OPENROUTER_DEFAULT_ENDPOINT.to_string())
            } else {
                None
            };
        }
        Some(url) => {
            updated.api_url = Some(url);
        }
        None if switching_provider => {
            updated.api_url = match canonical_id {
                "openrouter" => {
                    Some(crate::providers::catalog::OPENROUTER_DEFAULT_ENDPOINT.to_string())
                }
                "compatible" => {
                    Some(crate::providers::catalog::COMPATIBLE_DEFAULT_ENDPOINT.to_string())
                }
                _ => None,
            };
        }
        None => {}
    }

    if let Some(model) = request.model.as_deref().map(str::trim) {
        if model.is_empty() {
            updated.default_model = None;
        } else {
            updated.default_model = Some(model.to_string());
        }
    }

    if request.clear_api_key.unwrap_or(false) {
        updated.api_key = None;
    } else if let Some(key) = request.api_key.as_deref().map(str::trim) {
        if !key.is_empty() {
            updated.api_key = Some(key.to_string());
        }
    } else if switching_provider {
        // Never carry a previous provider's secret onto a newly selected provider.
        updated.api_key = None;
    }

    if let Err(error) = updated.validate() {
        return credential_error(
            StatusCode::BAD_REQUEST,
            &format!("Invalid configuration: {error}"),
        );
    }

    let restart_required = config_requires_restart(&current, &updated);

    if let Err(error) = updated.save().await {
        tracing::error!(%error, provider = canonical_id, "failed to save provider configuration");
        return credential_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Unable to save provider configuration",
        );
    }

    let api_key_configured = updated
        .api_key
        .as_deref()
        .is_some_and(|key| !key.trim().is_empty())
        || provider_env_key(canonical_id).is_some();
    let effective_url = updated
        .api_url
        .clone()
        .unwrap_or_else(|| default_endpoint_for_provider(canonical_id).to_string());
    let response_body = serde_json::json!({
        "status": "ok",
        "provider_id": canonical_id,
        "default_provider": updated.default_provider,
        "api_url": effective_url,
        "model": updated.default_model,
        "api_key_configured": api_key_configured,
        "restart_required": restart_required,
    });

    *state.config.lock() = updated;
    Json(response_body).into_response()
}

/// POST /api/providers/test — lightweight endpoint reachability and `/models` probe.
pub async fn handle_provider_test(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Result<Json<ProviderTestRequest>, JsonRejection>,
) -> Response {
    if let Err(response) = require_auth(&state, &headers, peer_addr) {
        return response.into_response();
    }

    let Json(request) = match body {
        Ok(request) => request,
        Err(_) => {
            return credential_error(
                StatusCode::BAD_REQUEST,
                "Invalid JSON body for provider test",
            );
        }
    };

    let Some(canonical_id) = normalize_probe_provider_id(&request.provider_id) else {
        return credential_error(
            StatusCode::BAD_REQUEST,
            "Unsupported provider_id (supported: openai-api, openrouter, gemini, compatible)",
        );
    };

    let config = state.config.lock().clone();
    let active_canonical = config
        .default_provider
        .as_deref()
        .map(str::trim)
        .map(crate::providers::canonical_provider_name)
        .unwrap_or("");
    let matches_active = active_canonical == canonical_id
        || (canonical_id == "openai-api" && active_canonical == "openai");

    let endpoint = request
        .api_url
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            if matches_active {
                config
                    .api_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(ToOwned::to_owned)
            } else {
                None
            }
        })
        .unwrap_or_else(|| default_endpoint_for_provider(canonical_id).to_string());

    let resolved_key = request
        .api_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| {
            if canonical_id == "openai-api" {
                config
                    .openai_api_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(ToOwned::to_owned)
            } else {
                None
            }
        })
        .or_else(|| {
            if matches_active {
                config
                    .api_key
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(ToOwned::to_owned)
            } else {
                None
            }
        })
        .or_else(|| provider_env_key(canonical_id));

    let _ = request.model;
    let result = probe_provider_endpoint(canonical_id, &endpoint, resolved_key.as_deref()).await;
    Json(result).into_response()
}

// ── Bearer token auth extractor ─────────────────────────────────

/// Extract and validate bearer token from Authorization header.
fn extract_bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|auth| auth.strip_prefix("Bearer "))
}

/// Verify bearer token against PairingGuard. Returns error response if unauthorized.
pub(super) fn require_auth(
    state: &AppState,
    headers: &HeaderMap,
    peer_addr: SocketAddr,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if super::request_is_authenticated(&state.pairing, peer_addr, headers) {
        return Ok(());
    }
    Err((
        StatusCode::UNAUTHORIZED,
        Json(serde_json::json!({
            "error": "Unauthorized — pair first via POST /pair, then send Authorization: Bearer <token>"
        })),
    ))
}

/// Reload the complete catalog from the active config directory.
/// This mutation requires a valid bearer token, except for trusted local UI requests.
pub async fn handle_api_catalog_reload(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if !extract_bearer_token(&headers)
        .is_some_and(|token| state.pairing.is_valid_bearer_token(token))
        && !super::is_local_ui_request(peer_addr, &headers)
    {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": "A valid paired bearer token is required"
            })),
        );
    }
    let directory = {
        let config = state.config.lock();
        config.config_path.parent().map(FsPath::to_path_buf)
    };
    let Some(directory) = directory else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": "Active config directory is unavailable"
            })),
        );
    };
    match crate::model_catalog::global().load_from_dir(&directory) {
        Ok(()) => (StatusCode::OK, Json(serde_json::json!({"reloaded": true}))),
        Err(_) => {
            // TOML errors can contain source lines. Never put file payloads in daemon logs.
            tracing::warn!("Model catalog reload rejected; last valid snapshot retained");
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "error": "Catalog reload failed; last valid snapshot retained"
                })),
            )
        }
    }
}

// ── Query parameters ─────────────────────────────────────────────

#[derive(Deserialize)]
pub struct MemoryQuery {
    pub query: Option<String>,
    pub category: Option<String>,
}

#[derive(Deserialize)]
pub struct MemoryStoreBody {
    pub key: String,
    pub content: String,
    pub category: Option<String>,
}

#[derive(Deserialize)]
pub struct CronAddBody {
    pub name: Option<String>,
    pub schedule: String,
    pub command: String,
    pub tz: Option<String>,
}

pub use super::logs_api::LogsQuery;

// ── Handlers ────────────────────────────────────────────────────

#[cfg(test)]
use super::history_format::clean_persisted_user_message;
use super::history_format::{build_history_entries, clean_session_messages_from_record};
#[cfg(test)]
use super::logs_api::extract_log_timestamp;

pub async fn handle_api_session(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(thread_id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    require_auth(&state, &headers, peer_addr)?;

    use crate::agent::{TaskStore, task_store::SqliteTaskStore};
    let workspace = state.config.lock().workspace_dir.clone();
    let store = std::sync::Arc::new(SqliteTaskStore::new(&workspace).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": "Failed to open task store"})),
        )
    })?);

    let pin = if thread_id.starts_with("profiled-") {
        let store = store.clone();
        let id = thread_id.clone();
        tokio::task::spawn_blocking(move || store.skill_profile(&id))
            .await
            .map_err(|_| profile_storage_error())?
            .map_err(|_| profile_storage_error())?
    } else {
        None
    };
    let record = store
        .load_by_thread_id(&thread_id)
        .await
        .map_err(|_| profile_storage_error())?;
    let mut payload = match record {
        Some(record) => session_payload(record),
        None if pin.is_some() => serde_json::json!({"thread_id": thread_id, "messages": []}),
        None => {
            return Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"error": "Session not found"})),
            ));
        }
    };
    if let Some((id, revision)) = pin {
        let name = crate::skills::profile::summaries()
            .into_iter()
            .find(|profile| profile.id == id)
            .map(|profile| profile.name);
        let mut metadata = serde_json::json!({"id": id, "catalog_revision": revision});
        if let Some(name) = name {
            metadata["name"] = serde_json::json!(name);
        }
        payload["skill_profile"] = metadata;
    }
    Ok(Json(payload))
}

fn profile_storage_error() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({"error": "Failed to load session"})),
    )
}

pub(super) fn session_payload(record: crate::agent::TaskRecord) -> serde_json::Value {
    let id = record.thread_id.clone();
    serde_json::json!({
        "thread_id": id,
        "messages": clean_session_messages_from_record(&record)
    })
}

pub async fn handle_api_history(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    require_auth(&state, &headers, peer_addr)?;

    let config = state.config.lock().clone();
    let store = match crate::agent::create_task_store(&config.workspace_dir) {
        Ok(s) => s,
        Err(e) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("Failed to open task store: {e}") })),
            ));
        }
    };

    let records = match store.list_recent_tasks(50).await {
        Ok(r) => r,
        Err(e) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": format!("Failed to list recent tasks: {e}") })),
            ));
        }
    };

    Ok(Json(history_payload(records)))
}

pub(super) fn history_payload(records: Vec<crate::agent::TaskRecord>) -> serde_json::Value {
    let entries = build_history_entries(records);
    serde_json::json!({ "history": entries })
}

fn bad_request(message: impl Into<String>) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": message.into() })),
    )
}

fn validate_cron_mutation_enabled(
    config: &crate::config::Config,
    action: &str,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if config.cron.enabled {
        Ok(())
    } else {
        Err(bad_request(format!(
            "cron is disabled by config (cron.enabled=false); cannot perform '{action}'"
        )))
    }
}

fn build_cron_api_schedule(
    config: &crate::config::Config,
    body: CronAddBody,
) -> Result<(Option<String>, crate::cron::Schedule, String), (StatusCode, Json<serde_json::Value>)>
{
    let schedule_expr = body.schedule.trim();
    if schedule_expr.is_empty() {
        return Err(bad_request("schedule must not be empty"));
    }

    let command = body.command.trim();
    if command.is_empty() {
        return Err(bad_request("command must not be empty"));
    }

    let security =
        crate::security::SecurityPolicy::from_config(&config.autonomy, &config.workspace_dir);
    if let Err(reason) = security.validate_command_execution(command, false) {
        return Err(bad_request(reason));
    }

    let schedule = crate::cron::Schedule::Cron {
        expr: schedule_expr.to_string(),
        tz: body.tz.and_then(|tz| {
            let trimmed = tz.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        }),
    };

    let name = body.name.and_then(|name| {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    });

    Ok((name, schedule, command.to_string()))
}

/// GET /api/logs — local daemon logs and structured runtime trace events
pub async fn handle_api_logs(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<LogsQuery>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let config = state.config.lock().clone();
    let logs = super::logs_api::collect_logs(&config, &params);
    Json(serde_json::json!({ "logs": logs })).into_response()
}

/// GET /api/status — system status overview
pub async fn handle_api_status(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let config = state.config.lock().clone();
    let health = crate::health::snapshot();

    let mut channels = serde_json::Map::new();

    for (channel, present) in config.channels_config.channels() {
        channels.insert(channel.name().to_string(), serde_json::Value::Bool(present));
    }

    let body = serde_json::json!({
        "provider": config.default_provider,
        "model": super::current_model(&state).ok(),
        "reasoning_effort": config.runtime.reasoning_effort,
        "temperature": state.temperature,
        "uptime_seconds": health.uptime_seconds,
        "gateway_port": config.gateway.port,
        "locale": "en",
        "memory_backend": state.mem.name(),
        "paired": state.pairing.is_paired(),
        "channels": channels,
        "health": health,
    });

    Json(body).into_response()
}

/// GET /api/config — current config (api_key masked)
pub async fn handle_api_config_get(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let config = state.config.lock().clone();

    // Serialize to TOML after masking sensitive fields.
    let masked_config = mask_sensitive_fields(&config);
    let toml_str = match toml::to_string_pretty(&masked_config) {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": format!("Failed to serialize config: {e}")})),
            )
                .into_response();
        }
    };

    Json(serde_json::json!({
        "format": "toml",
        "content": toml_str,
    }))
    .into_response()
}

/// Canonical configuration sections that require a daemon restart when modified.
/// Shared directly between `config_requires_restart()` and `GET /api/config/schema`.
pub const RESTART_REQUIRED_SECTIONS: &[&str] = &[
    "gateway",
    "memory",
    "autonomy",
    "observability",
    "channels_config",
    "runtime",
    "cost",
    "reliability",
    "composio",
    "one",
    "browser",
    "http_request",
    "web_fetch",
    "agents",
];

/// Canonical root-level configuration keys that require a daemon restart when modified.
pub const RESTART_REQUIRED_ROOT_KEYS: &[&str] = &[
    "default_provider",
    "api_key",
    "api_url",
    "default_temperature",
];

/// GET /api/config/schema — live config schema metadata, active providers, restart sections, and path suggestions.
pub async fn handle_api_config_schema(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let config = state.config.lock().clone();
    let codex_connected = super::codex::is_connected(&config).await.unwrap_or(false);
    let supported_providers =
        crate::providers::catalog::list_inference_providers(&config, codex_connected);

    let masked_config = mask_sensitive_fields(&config);
    let config_json = match serde_json::to_value(&masked_config) {
        Ok(value) => value,
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": format!("Failed to serialize config JSON: {error}")
                })),
            )
                .into_response();
        }
    };

    let workspace_dir = config.workspace_dir.clone();
    let config_path = config.config_path.clone();
    let config_dir = config_path
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| workspace_dir.clone());
    let skills_dir = workspace_dir.join("skills");
    let runtime_trace_path = workspace_dir.join("state").join("runtime-trace.jsonl");
    let audit_log_path = workspace_dir.join("state").join("audit.log");
    let estop_state_file = workspace_dir.join("estop-state.json");

    Json(serde_json::json!({
        "schema_version": "owly.config_schema.v1",
        "supported_providers": supported_providers,
        "restart_required_sections": RESTART_REQUIRED_SECTIONS,
        "restart_required_root_keys": RESTART_REQUIRED_ROOT_KEYS,
        "path_suggestions": {
            "workspace_dir": workspace_dir.display().to_string(),
            "config_path": config_path.display().to_string(),
            "config_dir": config_dir.display().to_string(),
            "skills_dir": skills_dir.display().to_string(),
            "runtime_trace_path": runtime_trace_path.display().to_string(),
            "audit_log_path": audit_log_path.display().to_string(),
            "estop_state_file": estop_state_file.display().to_string(),
        },
        "config_json": config_json,
    }))
    .into_response()
}

/// PUT /api/config — update config from TOML body
fn config_requires_restart(prev: &crate::config::Config, next: &crate::config::Config) -> bool {
    if prev.default_provider != next.default_provider
        || prev.api_key != next.api_key
        || prev.api_url != next.api_url
        || (prev.default_temperature - next.default_temperature).abs() > f64::EPSILON
    {
        return true;
    }

    let (Ok(prev_json), Ok(next_json)) = (serde_json::to_value(prev), serde_json::to_value(next))
    else {
        return true;
    };

    RESTART_REQUIRED_SECTIONS
        .iter()
        .any(|section| prev_json.get(*section) != next_json.get(*section))
}

pub async fn handle_api_config_put(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: String,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    // Parse the incoming TOML
    let incoming: crate::config::Config = match toml::from_str(&body) {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": format!("Invalid TOML: {e}")})),
            )
                .into_response();
        }
    };

    let _config_write = state.config_update_lock.lock().await;
    let current_config = state.config.lock().clone();
    let new_config = hydrate_config_for_save(incoming, &current_config);

    if let Err(e) = new_config.validate() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": format!("Invalid config: {e}")})),
        )
            .into_response();
    }

    let restart_required = config_requires_restart(&current_config, &new_config);

    // Save to disk
    if let Err(e) = new_config.save().await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": format!("Failed to save config: {e}")})),
        )
            .into_response();
    }

    // Update in-memory config
    *state.config.lock() = new_config;

    Json(serde_json::json!({
        "status": "ok",
        "restart_required": restart_required,
    }))
    .into_response()
}

/// GET /api/tools — list registered tool specs
pub async fn handle_api_tools(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let tools: Vec<serde_json::Value> = state
        .tools_registry
        .iter()
        .map(|spec| {
            serde_json::json!({
                "name": spec.name,
                "description": spec.description,
                "parameters": spec.parameters,
            })
        })
        .collect();

    Json(serde_json::json!({"tools": tools})).into_response()
}

/// GET /api/cron — list cron jobs
pub async fn handle_api_cron_list(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let config = state.config.lock().clone();
    match crate::cron::list_jobs(&config) {
        Ok(jobs) => {
            let jobs_json: Vec<serde_json::Value> = jobs
                .iter()
                .map(|job| {
                    serde_json::json!({
                        "id": job.id,
                        "name": job.name,
                        "command": job.command,
                        "schedule": job.schedule,
                        "expression": job.expression,
                        "next_run": job.next_run.to_rfc3339(),
                        "last_run": job.last_run.map(|t| t.to_rfc3339()),
                        "last_status": job.last_status,
                        "enabled": job.enabled,
                        "job_type": job.job_type,
                        "delete_after_run": job.delete_after_run,
                    })
                })
                .collect();
            Json(serde_json::json!({"jobs": jobs_json})).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": format!("Failed to list cron jobs: {e}")})),
        )
            .into_response(),
    }
}

/// POST /api/cron — add a new cron job
pub async fn handle_api_cron_add(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<CronAddBody>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let config = state.config.lock().clone();
    if let Err(err) = validate_cron_mutation_enabled(&config, "add") {
        return err.into_response();
    }

    let (name, schedule, command) = match build_cron_api_schedule(&config, body) {
        Ok(validated) => validated,
        Err(err) => return err.into_response(),
    };

    match crate::cron::add_shell_job(&config, name, schedule, &command) {
        Ok(job) => Json(serde_json::json!({
            "status": "ok",
            "job": {
                "id": job.id,
                "name": job.name,
                "command": job.command,
                "schedule": job.schedule,
                "expression": job.expression,
                "next_run": job.next_run.to_rfc3339(),
                "enabled": job.enabled,
            }
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": format!("Failed to add cron job: {e}")})),
        )
            .into_response(),
    }
}

/// DELETE /api/cron/:id — remove a cron job
pub async fn handle_api_cron_delete(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let config = state.config.lock().clone();
    if let Err(err) = validate_cron_mutation_enabled(&config, "remove") {
        return err.into_response();
    }

    match crate::cron::remove_job(&config, &id) {
        Ok(()) => Json(serde_json::json!({"status": "ok"})).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": format!("Failed to remove cron job: {e}")})),
        )
            .into_response(),
    }
}

/// GET /api/providers — list approved inference providers with status and setup capabilities
pub async fn handle_api_providers(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let config = state.config.lock().clone();
    let connected = match super::codex::is_connected(&config).await {
        Ok(connected) => connected,
        Err(_) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": "Unable to read provider credentials"})),
            )
                .into_response();
        }
    };
    let providers = crate::providers::catalog::list_inference_providers(&config, connected);
    Json(serde_json::json!({"providers": providers})).into_response()
}

/// GET /api/channels — list supported messaging channels and whether each is configured
pub async fn handle_api_channels(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let cfg = &state.config.lock().channels_config;
    let channels = serde_json::json!([
        { "id": "telegram", "name": "Telegram", "configured": cfg.telegram.is_some() },
        { "id": "discord", "name": "Discord", "configured": cfg.discord.is_some() },
        { "id": "slack", "name": "Slack", "configured": cfg.slack.is_some() },
        { "id": "imessage", "name": "iMessage", "configured": cfg.imessage.is_some() },
        { "id": "matrix", "name": "Matrix", "configured": cfg.matrix.is_some() },
        { "id": "irc", "name": "IRC", "configured": cfg.irc.is_some() },
        { "id": "email", "name": "Email", "configured": cfg.email.is_some() },
        { "id": "webhook", "name": "Webhook", "configured": cfg.webhook.is_some() }
    ]);
    Json(serde_json::json!({"channels": channels})).into_response()
}

/// GET /api/host/capabilities — list local host capabilities available on this daemon host
pub async fn handle_api_host_capabilities(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let config = state.config.lock().clone();
    let capabilities = serde_json::json!([
        { "id": "shell", "name": "Shell", "available": true },
        { "id": "filesystem", "name": "File System", "available": true },
        { "id": "browser", "name": "Browser", "available": config.browser.enabled },
        { "id": "cron", "name": "Cron", "available": config.cron.enabled },
        { "id": "macos-skills", "name": "macOS App Skills", "available": cfg!(target_os = "macos") }
    ]);
    Json(serde_json::json!({
        "platform": std::env::consts::OS,
        "capabilities": capabilities
    }))
    .into_response()
}

pub async fn list_skill_profiles(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if let Err(response) = require_auth(&state, &headers, peer) {
        return response.into_response();
    }
    Json(serde_json::json!({"profiles": crate::skills::profile::summaries()})).into_response()
}

pub async fn get_skill_profile(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(profile_id): Path<String>,
) -> Response {
    if let Err(response) = require_auth(&state, &headers, peer) {
        return response.into_response();
    }
    if !crate::skills::profile::exists(&profile_id) {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": "Unknown skill profile"})),
        )
            .into_response();
    }
    let workspace = state.config.lock().workspace_dir.clone();
    match tokio::task::spawn_blocking(move || {
        crate::skills::profile::inspect(&workspace, &profile_id)
    })
    .await
    {
        Ok(Some(preview)) => Json(preview).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub async fn start_profiled_conversation(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(profile_id): Path<String>,
) -> Response {
    use crate::{agent::task_store::SqliteTaskStore, skills::profile};
    if let Err(response) = require_auth(&state, &headers, peer) {
        return response.into_response();
    }
    if !profile::exists(&profile_id) {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": "Unknown skill profile"})),
        )
            .into_response();
    }
    let workspace = state.config.lock().workspace_dir.clone();
    let result = tokio::task::spawn_blocking(move || {
        let selection = profile::inspect(&workspace, &profile_id).ok_or(StatusCode::NOT_FOUND)?;
        if !selection.ready {
            return Err(StatusCode::CONFLICT);
        }
        profile::load(&workspace, &profile_id, &selection.catalog_revision)
            .map_err(|_| StatusCode::CONFLICT)?;
        SqliteTaskStore::new(&workspace)
            .and_then(|store| {
                store.start_skill_profile_thread(&profile_id, &selection.catalog_revision)
            })
            .map(|thread| (thread, profile_id, selection.catalog_revision))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await;
    match result {
        Ok(Ok((thread_id, profile_id, revision))) => (
            StatusCode::CREATED,
            Json(serde_json::json!({
                "thread_id": thread_id,
                "profile_id": profile_id,
                "catalog_revision": revision,
            })),
        )
            .into_response(),
        Ok(Err(StatusCode::CONFLICT)) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "The reviewed skill profile is unavailable on this daemon"
            })),
        )
            .into_response(),
        _ => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub(super) async fn load_conversation_skills(
    state: &AppState,
    thread: &str,
) -> Result<Option<Vec<crate::skills::Skill>>, StatusCode> {
    use crate::{agent::task_store::SqliteTaskStore, skills::profile};
    if !thread.starts_with("profiled-") {
        return Ok(None);
    }
    let workspace = state.config.lock().workspace_dir.clone();
    let thread = thread.to_owned();
    tokio::task::spawn_blocking(move || {
        let pin = SqliteTaskStore::new(&workspace)
            .and_then(|store| store.skill_profile(&thread))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?;
        profile::load(&workspace, &pin.0, &pin.1)
            .map(Some)
            .map_err(|_| StatusCode::CONFLICT)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
}

/// GET /api/skills — list installed skills for desktop catalog views
pub async fn handle_api_skills(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let config = state.config.lock().clone();
    let skills = crate::skills::load_skills_with_runtime_context(&config.workspace_dir, &config);

    let entries: Vec<serde_json::Value> = skills
        .iter()
        .map(|skill| {
            serde_json::json!({
                "name": skill.name,
                "description": skill.description,
                "category": "Skills",
                "status": "Active",
            })
        })
        .collect();

    Json(serde_json::json!({"skills": entries})).into_response()
}

#[derive(Debug, Deserialize)]
pub struct CatalogReindexBody {
    #[serde(default)]
    pub catalog_dir: Option<String>,
    #[serde(default = "default_catalog_ecosystem")]
    pub ecosystem: String,
    #[serde(default = "default_catalog_license")]
    pub license: String,
    #[serde(default)]
    pub embedding_base_url: Option<String>,
    #[serde(default)]
    pub embedding_model: Option<String>,
    #[serde(default)]
    pub embedding_dims: Option<usize>,
}

fn default_catalog_ecosystem() -> String {
    "alirezarezvani".to_string()
}

fn default_catalog_license() -> String {
    "MIT".to_string()
}

/// POST /api/triage — 3-tier prompt triage, smart `"any"` role routing, verbatim partial omission,
/// and dependency-ordered chain compilation (`owly.handoff.batch.v1`).
pub async fn handle_api_triage(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<crate::skills::triage::TriageRequest>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    if body.prompt.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "prompt must not be empty" })),
        )
            .into_response();
    }

    let workspace_dir = state.config.lock().workspace_dir.clone();
    let db_path = workspace_dir.join("skills-catalog.db");
    let catalog = if db_path.exists() {
        crate::skills::catalog_index::SkillCatalogIndex::open(&db_path).ok()
    } else {
        None
    };

    let response = crate::skills::triage::triage_prompt(&body, catalog.as_ref());
    crate::observability::runtime_trace::record_event(
        "triage_decision",
        Some("planner"),
        None,
        None,
        None,
        Some(true),
        Some(&format!(
            "Triage resolved {:?} -> {} (requested: {}, buckets: {})",
            response.tier,
            response.resolved_role,
            response.role_mode_requested,
            response.active_buckets.len()
        )),
        serde_json::json!({
            "tier": response.tier,
            "resolved_role": response.resolved_role,
            "role_mode_requested": response.role_mode_requested,
            "active_focus_bucket": response.active_focus_bucket,
            "audience_clash": response.audience_clash,
            "bucket_count": response.active_buckets.len(),
            "used_fallback_default": response.used_fallback_default,
        }),
    );
    Json(response).into_response()
}

/// POST /api/skills/catalog/reindex — index a `SKILL.md` catalog directory into SQLite (`FTS5` +
/// optional MRL cosine embeddings via `OpenAiEmbedding` / local `llama-server --embedding`).
pub async fn handle_api_catalog_reindex(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<CatalogReindexBody>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let workspace_dir = state.config.lock().workspace_dir.clone();
    let catalog_dir = body
        .catalog_dir
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| workspace_dir.join("skills"));

    if !catalog_dir.exists() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": format!("catalog directory does not exist: {}", catalog_dir.display())
            })),
        )
            .into_response();
    }

    let db_path = workspace_dir.join("skills-catalog.db");
    let mut index = match crate::skills::catalog_index::SkillCatalogIndex::open(&db_path) {
        Ok(idx) => idx,
        Err(err) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({ "error": format!("failed to open catalog index: {err}") }),
                ),
            )
                .into_response();
        }
    };

    let embedder = body.embedding_base_url.as_deref().map(|base_url| {
        crate::memory::embeddings::OpenAiEmbedding::new(
            base_url,
            "local-no-key",
            body.embedding_model
                .as_deref()
                .unwrap_or("Qwen/Qwen3-Embedding-0.6B"),
            body.embedding_dims.unwrap_or(512),
        )
    });

    match index
        .index_directory(
            &catalog_dir,
            &body.ecosystem,
            &body.license,
            embedder
                .as_ref()
                .map(|e| e as &dyn crate::memory::embeddings::EmbeddingProvider),
        )
        .await
    {
        Ok(stats) => Json(stats).into_response(),
        Err(err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": format!("catalog indexing failed: {err}") })),
        )
            .into_response(),
    }
}

#[derive(Debug, Deserialize)]
pub struct WorkProductRequestBody {
    pub steps: Vec<crate::skills::triage::ObservedStepEvent>,
}

/// POST /api/work-product — deterministically assemble an `owly.work_product.v1` delivery packet
/// and activity changelog from observed execution step events.
pub async fn handle_api_work_product(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<WorkProductRequestBody>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let manifest = crate::skills::triage::build_work_product_manifest(&body.steps);
    Json(manifest).into_response()
}

/// POST /api/doctor — run diagnostics
pub async fn handle_api_doctor(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let config = state.config.lock().clone();
    let results = crate::doctor::diagnose(&config);

    let ok_count = results
        .iter()
        .filter(|r| r.severity == crate::doctor::Severity::Ok)
        .count();
    let warn_count = results
        .iter()
        .filter(|r| r.severity == crate::doctor::Severity::Warn)
        .count();
    let error_count = results
        .iter()
        .filter(|r| r.severity == crate::doctor::Severity::Error)
        .count();

    Json(serde_json::json!({
        "results": results,
        "summary": {
            "ok": ok_count,
            "warnings": warn_count,
            "errors": error_count,
        }
    }))
    .into_response()
}

/// GET /api/memory — list or search memory entries
pub async fn handle_api_memory_list(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Query(params): Query<MemoryQuery>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    if let Some(ref query) = params.query {
        // Search mode
        match state.mem.recall(query, 50, None).await {
            Ok(entries) => Json(serde_json::json!({"entries": entries})).into_response(),
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": format!("Memory recall failed: {e}")})),
            )
                .into_response(),
        }
    } else {
        // List mode
        let category = params.category.as_deref().map(|cat| match cat {
            "core" => crate::memory::MemoryCategory::Core,
            "daily" => crate::memory::MemoryCategory::Daily,
            "conversation" => crate::memory::MemoryCategory::Conversation,
            other => crate::memory::MemoryCategory::Custom(other.to_string()),
        });

        match state.mem.list(category.as_ref(), None).await {
            Ok(entries) => Json(serde_json::json!({"entries": entries})).into_response(),
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": format!("Memory list failed: {e}")})),
            )
                .into_response(),
        }
    }
}

/// POST /api/memory — store a memory entry
pub async fn handle_api_memory_store(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<MemoryStoreBody>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let category = body
        .category
        .as_deref()
        .map(|cat| match cat {
            "core" => crate::memory::MemoryCategory::Core,
            "daily" => crate::memory::MemoryCategory::Daily,
            "conversation" => crate::memory::MemoryCategory::Conversation,
            other => crate::memory::MemoryCategory::Custom(other.to_string()),
        })
        .unwrap_or(crate::memory::MemoryCategory::Core);

    match state
        .mem
        .store(&body.key, &body.content, category, None)
        .await
    {
        Ok(()) => Json(serde_json::json!({"status": "ok"})).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": format!("Memory store failed: {e}")})),
        )
            .into_response(),
    }
}

/// DELETE /api/memory/:key — delete a memory entry
pub async fn handle_api_memory_delete(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Path(key): Path<String>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    match state.mem.forget(&key).await {
        Ok(deleted) => {
            Json(serde_json::json!({"status": "ok", "deleted": deleted})).into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": format!("Memory forget failed: {e}")})),
        )
            .into_response(),
    }
}

/// GET /api/cost — cost summary
pub async fn handle_api_cost(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    if let Some(ref tracker) = state.cost_tracker {
        match tracker.get_summary() {
            Ok(summary) => Json(serde_json::json!({"cost": summary})).into_response(),
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": format!("Cost summary failed: {e}")})),
            )
                .into_response(),
        }
    } else {
        Json(serde_json::json!({
            "cost": {
                "session_cost_usd": 0.0,
                "daily_cost_usd": 0.0,
                "monthly_cost_usd": 0.0,
                "total_tokens": 0,
                "request_count": 0,
                "by_model": {},
            }
        }))
        .into_response()
    }
}

/// GET /api/cost/timeline — daily token usage trend
pub async fn handle_api_cost_timeline(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    if let Some(ref tracker) = state.cost_tracker {
        match tracker.get_daily_token_timeline(3660) {
            Ok(timeline) => Json(serde_json::json!({ "timeline": timeline })).into_response(),
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": format!("Cost timeline failed: {e}")})),
            )
                .into_response(),
        }
    } else {
        Json(serde_json::json!({ "timeline": [] })).into_response()
    }
}

/// GET /api/models/pricing — curated catalog model pricing and budget configuration
pub async fn handle_api_models_pricing(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let cost = state.config.lock().cost.clone();
    let models = crate::model_catalog::all_eligible_models();
    Json(serde_json::json!({
        "cost_config": {
            "enabled": cost.enabled,
            "daily_limit_usd": cost.daily_limit_usd,
            "monthly_limit_usd": cost.monthly_limit_usd,
            "warn_at_percent": cost.warn_at_percent,
            "allow_override": cost.allow_override,
        },
        "overrides": cost.prices,
        "models": models,
    }))
    .into_response()
}

/// GET /api/cli-tools — discovered CLI tools
pub async fn handle_api_cli_tools(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let tools = crate::tools::cli_discovery::discover_cli_tools(&[], &[]);

    Json(serde_json::json!({"cli_tools": tools})).into_response()
}

/// GET /api/health — component health snapshot
pub async fn handle_api_health(
    State(state): State<AppState>,
    ConnectInfo(peer_addr): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers, peer_addr) {
        return e.into_response();
    }

    let snapshot = crate::health::snapshot();
    Json(serde_json::json!({"health": snapshot})).into_response()
}

// ── Helpers ─────────────────────────────────────────────────────

fn is_masked_secret(value: &str) -> bool {
    value == MASKED_SECRET
}

fn mask_optional_secret(value: &mut Option<String>) {
    if value.is_some() {
        *value = Some(MASKED_SECRET.to_string());
    }
}

fn mask_required_secret(value: &mut String) {
    if !value.is_empty() {
        *value = MASKED_SECRET.to_string();
    }
}

fn mask_vec_secrets(values: &mut [String]) {
    for value in values.iter_mut() {
        if !value.is_empty() {
            *value = MASKED_SECRET.to_string();
        }
    }
}

#[allow(clippy::ref_option)]
fn restore_optional_secret(value: &mut Option<String>, current: &Option<String>) {
    if value.as_deref().is_some_and(is_masked_secret) {
        *value = current.clone();
    }
}

fn restore_required_secret(value: &mut String, current: &str) {
    if is_masked_secret(value) {
        *value = current.to_string();
    }
}

fn restore_vec_secrets(values: &mut [String], current: &[String]) {
    for (idx, value) in values.iter_mut().enumerate() {
        if is_masked_secret(value) {
            if let Some(existing) = current.get(idx) {
                *value = existing.clone();
            }
        }
    }
}

fn normalize_route_field(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

fn model_route_identity_matches(
    incoming: &crate::config::schema::ModelRouteConfig,
    current: &crate::config::schema::ModelRouteConfig,
) -> bool {
    normalize_route_field(&incoming.hint) == normalize_route_field(&current.hint)
        && normalize_route_field(&incoming.provider) == normalize_route_field(&current.provider)
        && normalize_route_field(&incoming.model) == normalize_route_field(&current.model)
}

fn model_route_provider_model_matches(
    incoming: &crate::config::schema::ModelRouteConfig,
    current: &crate::config::schema::ModelRouteConfig,
) -> bool {
    normalize_route_field(&incoming.provider) == normalize_route_field(&current.provider)
        && normalize_route_field(&incoming.model) == normalize_route_field(&current.model)
}

fn embedding_route_identity_matches(
    incoming: &crate::config::schema::EmbeddingRouteConfig,
    current: &crate::config::schema::EmbeddingRouteConfig,
) -> bool {
    normalize_route_field(&incoming.hint) == normalize_route_field(&current.hint)
        && normalize_route_field(&incoming.provider) == normalize_route_field(&current.provider)
        && normalize_route_field(&incoming.model) == normalize_route_field(&current.model)
}

fn embedding_route_provider_model_matches(
    incoming: &crate::config::schema::EmbeddingRouteConfig,
    current: &crate::config::schema::EmbeddingRouteConfig,
) -> bool {
    normalize_route_field(&incoming.provider) == normalize_route_field(&current.provider)
        && normalize_route_field(&incoming.model) == normalize_route_field(&current.model)
}

fn restore_model_route_api_keys(
    incoming: &mut [crate::config::schema::ModelRouteConfig],
    current: &[crate::config::schema::ModelRouteConfig],
) {
    let mut used_current = vec![false; current.len()];
    for incoming_route in incoming {
        if !incoming_route
            .api_key
            .as_deref()
            .is_some_and(is_masked_secret)
        {
            continue;
        }

        let exact_match_idx = current
            .iter()
            .enumerate()
            .find(|(idx, current_route)| {
                !used_current[*idx] && model_route_identity_matches(incoming_route, current_route)
            })
            .map(|(idx, _)| idx);

        let match_idx = exact_match_idx.or_else(|| {
            current
                .iter()
                .enumerate()
                .find(|(idx, current_route)| {
                    !used_current[*idx]
                        && model_route_provider_model_matches(incoming_route, current_route)
                })
                .map(|(idx, _)| idx)
        });

        if let Some(idx) = match_idx {
            used_current[idx] = true;
            incoming_route.api_key = current[idx].api_key.clone();
        } else {
            // Never persist UI placeholders to disk when no safe restore target exists.
            incoming_route.api_key = None;
        }
    }
}

fn restore_embedding_route_api_keys(
    incoming: &mut [crate::config::schema::EmbeddingRouteConfig],
    current: &[crate::config::schema::EmbeddingRouteConfig],
) {
    let mut used_current = vec![false; current.len()];
    for incoming_route in incoming {
        if !incoming_route
            .api_key
            .as_deref()
            .is_some_and(is_masked_secret)
        {
            continue;
        }

        let exact_match_idx = current
            .iter()
            .enumerate()
            .find(|(idx, current_route)| {
                !used_current[*idx]
                    && embedding_route_identity_matches(incoming_route, current_route)
            })
            .map(|(idx, _)| idx);

        let match_idx = exact_match_idx.or_else(|| {
            current
                .iter()
                .enumerate()
                .find(|(idx, current_route)| {
                    !used_current[*idx]
                        && embedding_route_provider_model_matches(incoming_route, current_route)
                })
                .map(|(idx, _)| idx)
        });

        if let Some(idx) = match_idx {
            used_current[idx] = true;
            incoming_route.api_key = current[idx].api_key.clone();
        } else {
            // Never persist UI placeholders to disk when no safe restore target exists.
            incoming_route.api_key = None;
        }
    }
}

fn mask_sensitive_fields(config: &crate::config::Config) -> crate::config::Config {
    let mut masked = config.clone();

    mask_optional_secret(&mut masked.api_key);
    mask_optional_secret(&mut masked.openai_api_key);
    mask_vec_secrets(&mut masked.reliability.api_keys);
    mask_vec_secrets(&mut masked.gateway.paired_tokens);
    mask_optional_secret(&mut masked.composio.api_key);
    mask_optional_secret(&mut masked.browser.computer_use.api_key);
    mask_optional_secret(&mut masked.web_search.brave_api_key);
    mask_optional_secret(&mut masked.storage.provider.config.db_url);
    mask_optional_secret(&mut masked.memory.qdrant.api_key);
    if let Some(cloudflare) = masked.tunnel.cloudflare.as_mut() {
        mask_required_secret(&mut cloudflare.token);
    }
    if let Some(ngrok) = masked.tunnel.ngrok.as_mut() {
        mask_required_secret(&mut ngrok.auth_token);
    }

    for agent in masked.agents.values_mut() {
        mask_optional_secret(&mut agent.api_key);
    }
    for route in &mut masked.model_routes {
        mask_optional_secret(&mut route.api_key);
    }
    for route in &mut masked.embedding_routes {
        mask_optional_secret(&mut route.api_key);
    }

    if let Some(telegram) = masked.channels_config.telegram.as_mut() {
        mask_required_secret(&mut telegram.bot_token);
    }
    if let Some(discord) = masked.channels_config.discord.as_mut() {
        mask_required_secret(&mut discord.bot_token);
    }
    if let Some(slack) = masked.channels_config.slack.as_mut() {
        mask_required_secret(&mut slack.bot_token);
        mask_optional_secret(&mut slack.app_token);
    }
    if let Some(webhook) = masked.channels_config.webhook.as_mut() {
        mask_optional_secret(&mut webhook.secret);
    }
    if let Some(matrix) = masked.channels_config.matrix.as_mut() {
        mask_required_secret(&mut matrix.access_token);
    }
    if let Some(irc) = masked.channels_config.irc.as_mut() {
        mask_optional_secret(&mut irc.server_password);
        mask_optional_secret(&mut irc.nickserv_password);
        mask_optional_secret(&mut irc.sasl_password);
    }
    if let Some(email) = masked.channels_config.email.as_mut() {
        mask_required_secret(&mut email.password);
    }
    masked
}

fn restore_masked_sensitive_fields(
    incoming: &mut crate::config::Config,
    current: &crate::config::Config,
) {
    restore_optional_secret(&mut incoming.api_key, &current.api_key);
    restore_optional_secret(&mut incoming.openai_api_key, &current.openai_api_key);
    restore_vec_secrets(
        &mut incoming.gateway.paired_tokens,
        &current.gateway.paired_tokens,
    );
    restore_vec_secrets(
        &mut incoming.reliability.api_keys,
        &current.reliability.api_keys,
    );
    restore_optional_secret(&mut incoming.composio.api_key, &current.composio.api_key);
    restore_optional_secret(
        &mut incoming.browser.computer_use.api_key,
        &current.browser.computer_use.api_key,
    );
    restore_optional_secret(
        &mut incoming.web_search.brave_api_key,
        &current.web_search.brave_api_key,
    );
    restore_optional_secret(
        &mut incoming.storage.provider.config.db_url,
        &current.storage.provider.config.db_url,
    );
    restore_optional_secret(
        &mut incoming.memory.qdrant.api_key,
        &current.memory.qdrant.api_key,
    );
    if let (Some(incoming_tunnel), Some(current_tunnel)) = (
        incoming.tunnel.cloudflare.as_mut(),
        current.tunnel.cloudflare.as_ref(),
    ) {
        restore_required_secret(&mut incoming_tunnel.token, &current_tunnel.token);
    }
    if let (Some(incoming_tunnel), Some(current_tunnel)) = (
        incoming.tunnel.ngrok.as_mut(),
        current.tunnel.ngrok.as_ref(),
    ) {
        restore_required_secret(&mut incoming_tunnel.auth_token, &current_tunnel.auth_token);
    }

    for (name, agent) in &mut incoming.agents {
        if let Some(current_agent) = current.agents.get(name) {
            restore_optional_secret(&mut agent.api_key, &current_agent.api_key);
        }
    }
    restore_model_route_api_keys(&mut incoming.model_routes, &current.model_routes);
    restore_embedding_route_api_keys(&mut incoming.embedding_routes, &current.embedding_routes);

    if let (Some(incoming_ch), Some(current_ch)) = (
        incoming.channels_config.telegram.as_mut(),
        current.channels_config.telegram.as_ref(),
    ) {
        restore_required_secret(&mut incoming_ch.bot_token, &current_ch.bot_token);
    }
    if let (Some(incoming_ch), Some(current_ch)) = (
        incoming.channels_config.discord.as_mut(),
        current.channels_config.discord.as_ref(),
    ) {
        restore_required_secret(&mut incoming_ch.bot_token, &current_ch.bot_token);
    }
    if let (Some(incoming_ch), Some(current_ch)) = (
        incoming.channels_config.slack.as_mut(),
        current.channels_config.slack.as_ref(),
    ) {
        restore_required_secret(&mut incoming_ch.bot_token, &current_ch.bot_token);
        restore_optional_secret(&mut incoming_ch.app_token, &current_ch.app_token);
    }
    if let (Some(incoming_ch), Some(current_ch)) = (
        incoming.channels_config.webhook.as_mut(),
        current.channels_config.webhook.as_ref(),
    ) {
        restore_optional_secret(&mut incoming_ch.secret, &current_ch.secret);
    }
    if let (Some(incoming_ch), Some(current_ch)) = (
        incoming.channels_config.matrix.as_mut(),
        current.channels_config.matrix.as_ref(),
    ) {
        restore_required_secret(&mut incoming_ch.access_token, &current_ch.access_token);
    }
    if let (Some(incoming_ch), Some(current_ch)) = (
        incoming.channels_config.irc.as_mut(),
        current.channels_config.irc.as_ref(),
    ) {
        restore_optional_secret(
            &mut incoming_ch.server_password,
            &current_ch.server_password,
        );
        restore_optional_secret(
            &mut incoming_ch.nickserv_password,
            &current_ch.nickserv_password,
        );
        restore_optional_secret(&mut incoming_ch.sasl_password, &current_ch.sasl_password);
    }
    if let (Some(incoming_ch), Some(current_ch)) = (
        incoming.channels_config.email.as_mut(),
        current.channels_config.email.as_ref(),
    ) {
        restore_required_secret(&mut incoming_ch.password, &current_ch.password);
    }
}

fn hydrate_config_for_save(
    mut incoming: crate::config::Config,
    current: &crate::config::Config,
) -> crate::config::Config {
    restore_masked_sensitive_fields(&mut incoming, current);
    // These are runtime-computed fields skipped from TOML serialization.
    incoming.config_path = current.config_path.clone();
    incoming.workspace_dir = current.workspace_dir.clone();
    incoming
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masking_keeps_toml_valid_and_preserves_api_keys_type() {
        let mut cfg = crate::config::Config::default();
        cfg.api_key = Some("sk-live-123".to_string());
        cfg.openai_api_key = Some("sk-openai-live-123".to_string());
        cfg.reliability.api_keys = vec!["rk-1".to_string(), "rk-2".to_string()];
        cfg.gateway.paired_tokens = vec!["pair-token-1".to_string()];
        cfg.tunnel.cloudflare = Some(crate::config::schema::CloudflareTunnelConfig {
            token: "cf-token".to_string(),
        });
        cfg.memory.qdrant.api_key = Some("qdrant-key".to_string());
        cfg.channels_config.email = Some(crate::channels::email_channel::EmailConfig {
            imap_host: "imap.example.com".to_string(),
            imap_port: 993,
            imap_folder: "INBOX".to_string(),
            smtp_host: "smtp.example.com".to_string(),
            smtp_port: 465,
            smtp_tls: true,
            username: "agent@example.com".to_string(),
            password: "email-password-secret".to_string(),
            from_address: "agent@example.com".to_string(),
            idle_timeout_secs: 1740,
            allowed_senders: vec!["*".to_string()],
        });
        cfg.model_routes = vec![crate::config::schema::ModelRouteConfig {
            hint: "reasoning".to_string(),
            provider: "openrouter".to_string(),
            model: "anthropic/synthetic-model-017".to_string(),
            api_key: Some("route-model-key".to_string()),
        }];
        cfg.embedding_routes = vec![crate::config::schema::EmbeddingRouteConfig {
            hint: "semantic".to_string(),
            provider: "openai".to_string(),
            model: "synthetic-embedding-model".to_string(),
            dimensions: Some(1536),
            api_key: Some("route-embed-key".to_string()),
        }];

        let masked = mask_sensitive_fields(&cfg);
        let toml = toml::to_string_pretty(&masked).expect("masked config should serialize");
        let parsed: crate::config::Config =
            toml::from_str(&toml).expect("masked config should remain valid TOML for Config");

        assert_eq!(parsed.api_key.as_deref(), Some(MASKED_SECRET));
        assert_eq!(parsed.openai_api_key.as_deref(), Some(MASKED_SECRET));
        assert_eq!(
            parsed.reliability.api_keys,
            vec![MASKED_SECRET.to_string(), MASKED_SECRET.to_string()]
        );
        assert_eq!(
            parsed.gateway.paired_tokens,
            vec![MASKED_SECRET.to_string()]
        );
        assert_eq!(
            parsed.tunnel.cloudflare.as_ref().map(|v| v.token.as_str()),
            Some(MASKED_SECRET)
        );
        assert_eq!(parsed.memory.qdrant.api_key.as_deref(), Some(MASKED_SECRET));
        assert_eq!(
            parsed
                .model_routes
                .first()
                .and_then(|v| v.api_key.as_deref()),
            Some(MASKED_SECRET)
        );
        assert_eq!(
            parsed
                .embedding_routes
                .first()
                .and_then(|v| v.api_key.as_deref()),
            Some(MASKED_SECRET)
        );
        assert_eq!(
            parsed
                .channels_config
                .email
                .as_ref()
                .map(|v| v.password.as_str()),
            Some(MASKED_SECRET)
        );
    }

    #[test]
    fn hydrate_config_for_save_restores_masked_secrets_and_paths() {
        let mut current = crate::config::Config::default();
        current.config_path = std::path::PathBuf::from("/tmp/current/config.toml");
        current.workspace_dir = std::path::PathBuf::from("/tmp/current/workspace");
        current.api_key = Some("real-key".to_string());
        current.openai_api_key = Some("real-openai-key".to_string());
        current.reliability.api_keys = vec!["r1".to_string(), "r2".to_string()];
        current.gateway.paired_tokens = vec!["pair-1".to_string(), "pair-2".to_string()];
        current.tunnel.cloudflare = Some(crate::config::schema::CloudflareTunnelConfig {
            token: "cf-token-real".to_string(),
        });
        current.tunnel.ngrok = Some(crate::config::schema::NgrokTunnelConfig {
            auth_token: "ngrok-token-real".to_string(),
            domain: None,
        });
        current.memory.qdrant.api_key = Some("qdrant-real".to_string());
        current.channels_config.email = Some(crate::channels::email_channel::EmailConfig {
            imap_host: "imap.example.com".to_string(),
            imap_port: 993,
            imap_folder: "INBOX".to_string(),
            smtp_host: "smtp.example.com".to_string(),
            smtp_port: 465,
            smtp_tls: true,
            username: "agent@example.com".to_string(),
            password: "email-password-real".to_string(),
            from_address: "agent@example.com".to_string(),
            idle_timeout_secs: 1740,
            allowed_senders: vec!["*".to_string()],
        });
        current.model_routes = vec![
            crate::config::schema::ModelRouteConfig {
                hint: "reasoning".to_string(),
                provider: "openrouter".to_string(),
                model: "anthropic/synthetic-model-017".to_string(),
                api_key: Some("route-model-key-1".to_string()),
            },
            crate::config::schema::ModelRouteConfig {
                hint: "fast".to_string(),
                provider: "openrouter".to_string(),
                model: "openai/synthetic-model-034".to_string(),
                api_key: Some("route-model-key-2".to_string()),
            },
        ];
        current.embedding_routes = vec![
            crate::config::schema::EmbeddingRouteConfig {
                hint: "semantic".to_string(),
                provider: "openai".to_string(),
                model: "synthetic-embedding-model".to_string(),
                dimensions: Some(1536),
                api_key: Some("route-embed-key-1".to_string()),
            },
            crate::config::schema::EmbeddingRouteConfig {
                hint: "archive".to_string(),
                provider: "custom:https://emb.example.com/v1".to_string(),
                model: "synthetic-embedding-alt".to_string(),
                dimensions: Some(1024),
                api_key: Some("route-embed-key-2".to_string()),
            },
        ];

        let mut incoming = mask_sensitive_fields(&current);
        incoming.default_model = Some("synthetic-model-034".to_string());
        // Simulate UI changing only one key and keeping the first masked.
        incoming.reliability.api_keys = vec![MASKED_SECRET.to_string(), "r2-new".to_string()];
        incoming.gateway.paired_tokens = vec![MASKED_SECRET.to_string(), "pair-2-new".to_string()];
        if let Some(cloudflare) = incoming.tunnel.cloudflare.as_mut() {
            cloudflare.token = MASKED_SECRET.to_string();
        }
        if let Some(ngrok) = incoming.tunnel.ngrok.as_mut() {
            ngrok.auth_token = MASKED_SECRET.to_string();
        }
        incoming.memory.qdrant.api_key = Some(MASKED_SECRET.to_string());
        if let Some(email) = incoming.channels_config.email.as_mut() {
            email.password = MASKED_SECRET.to_string();
        }
        incoming.model_routes[1].api_key = Some("route-model-key-2-new".to_string());
        incoming.embedding_routes[1].api_key = Some("route-embed-key-2-new".to_string());

        let hydrated = hydrate_config_for_save(incoming, &current);

        assert_eq!(hydrated.config_path, current.config_path);
        assert_eq!(hydrated.workspace_dir, current.workspace_dir);
        assert_eq!(hydrated.api_key, current.api_key);
        assert_eq!(hydrated.openai_api_key, current.openai_api_key);
        assert_eq!(
            hydrated.default_model.as_deref(),
            Some("synthetic-model-034")
        );
        assert_eq!(
            hydrated.reliability.api_keys,
            vec!["r1".to_string(), "r2-new".to_string()]
        );
        assert_eq!(
            hydrated.gateway.paired_tokens,
            vec!["pair-1".to_string(), "pair-2-new".to_string()]
        );
        assert_eq!(
            hydrated
                .tunnel
                .cloudflare
                .as_ref()
                .map(|v| v.token.as_str()),
            Some("cf-token-real")
        );
        assert_eq!(
            hydrated
                .tunnel
                .ngrok
                .as_ref()
                .map(|v| v.auth_token.as_str()),
            Some("ngrok-token-real")
        );
        assert_eq!(
            hydrated.memory.qdrant.api_key.as_deref(),
            Some("qdrant-real")
        );
        assert_eq!(
            hydrated.model_routes[0].api_key.as_deref(),
            Some("route-model-key-1")
        );
        assert_eq!(
            hydrated.model_routes[1].api_key.as_deref(),
            Some("route-model-key-2-new")
        );
        assert_eq!(
            hydrated.embedding_routes[0].api_key.as_deref(),
            Some("route-embed-key-1")
        );
        assert_eq!(
            hydrated.embedding_routes[1].api_key.as_deref(),
            Some("route-embed-key-2-new")
        );
        assert_eq!(
            hydrated
                .channels_config
                .email
                .as_ref()
                .map(|v| v.password.as_str()),
            Some("email-password-real")
        );
    }

    #[test]
    fn hydrate_config_for_save_restores_route_keys_by_identity_and_clears_unmatched_masks() {
        let mut current = crate::config::Config::default();
        current.model_routes = vec![
            crate::config::schema::ModelRouteConfig {
                hint: "reasoning".to_string(),
                provider: "openrouter".to_string(),
                model: "anthropic/synthetic-model-017".to_string(),
                api_key: Some("route-model-key-1".to_string()),
            },
            crate::config::schema::ModelRouteConfig {
                hint: "fast".to_string(),
                provider: "openrouter".to_string(),
                model: "openai/synthetic-model-034".to_string(),
                api_key: Some("route-model-key-2".to_string()),
            },
        ];
        current.embedding_routes = vec![
            crate::config::schema::EmbeddingRouteConfig {
                hint: "semantic".to_string(),
                provider: "openai".to_string(),
                model: "synthetic-embedding-model".to_string(),
                dimensions: Some(1536),
                api_key: Some("route-embed-key-1".to_string()),
            },
            crate::config::schema::EmbeddingRouteConfig {
                hint: "archive".to_string(),
                provider: "custom:https://emb.example.com/v1".to_string(),
                model: "synthetic-embedding-alt".to_string(),
                dimensions: Some(1024),
                api_key: Some("route-embed-key-2".to_string()),
            },
        ];

        let mut incoming = mask_sensitive_fields(&current);
        incoming.model_routes.swap(0, 1);
        incoming.embedding_routes.swap(0, 1);
        incoming
            .model_routes
            .push(crate::config::schema::ModelRouteConfig {
                hint: "new".to_string(),
                provider: "openai".to_string(),
                model: "synthetic-model-033".to_string(),
                api_key: Some(MASKED_SECRET.to_string()),
            });
        incoming
            .embedding_routes
            .push(crate::config::schema::EmbeddingRouteConfig {
                hint: "new-embed".to_string(),
                provider: "custom:https://emb2.example.com/v1".to_string(),
                model: "synthetic-embedding-small".to_string(),
                dimensions: Some(768),
                api_key: Some(MASKED_SECRET.to_string()),
            });

        let hydrated = hydrate_config_for_save(incoming, &current);

        assert_eq!(
            hydrated.model_routes[0].api_key.as_deref(),
            Some("route-model-key-2")
        );
        assert_eq!(
            hydrated.model_routes[1].api_key.as_deref(),
            Some("route-model-key-1")
        );
        assert_eq!(hydrated.model_routes[2].api_key, None);
        assert_eq!(
            hydrated.embedding_routes[0].api_key.as_deref(),
            Some("route-embed-key-2")
        );
        assert_eq!(
            hydrated.embedding_routes[1].api_key.as_deref(),
            Some("route-embed-key-1")
        );
        assert_eq!(hydrated.embedding_routes[2].api_key, None);
        assert!(
            hydrated
                .model_routes
                .iter()
                .all(|route| route.api_key.as_deref() != Some(MASKED_SECRET))
        );
        assert!(
            hydrated
                .embedding_routes
                .iter()
                .all(|route| route.api_key.as_deref() != Some(MASKED_SECRET))
        );
    }

    #[test]
    fn validate_cron_mutation_enabled_rejects_disabled_cron() {
        let mut config = crate::config::Config::default();
        config.cron.enabled = false;

        let err = validate_cron_mutation_enabled(&config, "add").unwrap_err();
        assert_eq!(err.0, StatusCode::BAD_REQUEST);
        assert!(
            err.1.0["error"]
                .as_str()
                .unwrap_or("")
                .contains("cron.enabled=false")
        );
    }

    #[test]
    fn build_cron_api_schedule_rejects_empty_command() {
        let config = crate::config::Config::default();
        let err = build_cron_api_schedule(
            &config,
            CronAddBody {
                name: Some("job".into()),
                schedule: "0 9 * * *".into(),
                command: "   ".into(),
                tz: None,
            },
        )
        .unwrap_err();

        assert_eq!(err.0, StatusCode::BAD_REQUEST);
        assert_eq!(err.1.0["error"], "command must not be empty");
    }

    #[test]
    fn build_cron_api_schedule_validates_command_policy_and_timezone() {
        let mut config = crate::config::Config::default();
        config.autonomy.allowed_commands = vec!["echo".into()];

        let (name, schedule, command) = build_cron_api_schedule(
            &config,
            CronAddBody {
                name: Some("  Morning Check  ".into()),
                schedule: " 0 9 * * * ".into(),
                command: " echo ok ".into(),
                tz: Some(" America/New_York ".into()),
            },
        )
        .unwrap();

        assert_eq!(name.as_deref(), Some("Morning Check"));
        assert_eq!(command, "echo ok");
        assert_eq!(
            schedule,
            crate::cron::Schedule::Cron {
                expr: "0 9 * * *".into(),
                tz: Some("America/New_York".into()),
            }
        );
    }

    #[test]
    fn build_cron_api_schedule_rejects_disallowed_command() {
        let mut config = crate::config::Config::default();
        config.autonomy.allowed_commands = vec!["echo".into()];

        let err = build_cron_api_schedule(
            &config,
            CronAddBody {
                name: None,
                schedule: "*/5 * * * *".into(),
                command: "curl https://example.com".into(),
                tz: None,
            },
        )
        .unwrap_err();

        assert_eq!(err.0, StatusCode::BAD_REQUEST);
        assert!(
            err.1.0["error"]
                .as_str()
                .unwrap_or("")
                .contains("Command not allowed by security policy")
        );
    }

    #[test]
    fn clean_persisted_user_message_strips_enrichment_prefixes() {
        let enriched = "[Task checkpoint]\nStep 1 ok\n\n[User message]\n[2026-11-13 10:15:00 UTC] summarize notes";
        assert_eq!(clean_persisted_user_message(enriched), "summarize notes");

        let plain = "[2026-11-13 10:15:00 UTC] hello world";
        assert_eq!(clean_persisted_user_message(plain), "hello world");
    }

    #[test]
    fn extract_log_timestamp_prefers_embedded_rfc3339() {
        let line = "2026-11-13T18:00:00Z INFO gateway started";
        let fallback = "2026-11-13T00:00:00+00:00";
        assert_eq!(
            extract_log_timestamp(line, fallback),
            "2026-11-13T18:00:00+00:00"
        );
        assert_eq!(extract_log_timestamp("WARN missing ts", fallback), fallback);
    }

    #[test]
    fn config_requires_restart_detects_non_hot_reloaded_sections() {
        let base = crate::config::Config::default();
        let mut model_only = base.clone();
        model_only.default_model = Some("gpt-5-mini".into());
        assert!(!config_requires_restart(&base, &model_only));

        let mut provider_changed = base.clone();
        provider_changed.default_provider = Some("openrouter".into());
        assert!(config_requires_restart(&base, &provider_changed));

        let mut gateway_changed = base.clone();
        gateway_changed.gateway.port = base.gateway.port.saturating_add(1);
        assert!(config_requires_restart(&base, &gateway_changed));
        assert!(RESTART_REQUIRED_SECTIONS.contains(&"gateway"));
    }

    #[tokio::test]
    async fn probe_provider_endpoint_lists_models_and_handles_auth_errors() {
        use wiremock::matchers::{header, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .and(header("authorization", "Bearer test-secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "data": [{ "id": "qwen3-coder" }, { "id": "gpt-4.1-mini" }]
            })))
            .mount(&server)
            .await;

        let ok = probe_provider_endpoint(
            "compatible",
            &format!("{}/v1", server.uri()),
            Some("test-secret"),
        )
        .await;
        assert!(ok.ok);
        assert_eq!(ok.status, "reachable");
        assert_eq!(ok.model_count, 2);
        assert_eq!(ok.sample_models, vec!["qwen3-coder", "gpt-4.1-mini"]);

        let unauth_server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/models"))
            .respond_with(ResponseTemplate::new(401).set_body_string("bad key: secret-leak"))
            .mount(&unauth_server)
            .await;
        let denied = probe_provider_endpoint(
            "openrouter",
            &format!("{}/v1", unauth_server.uri()),
            Some("secret-leak"),
        )
        .await;
        assert!(!denied.ok);
        assert_eq!(denied.status, "unauthorized");
        assert!(!denied.message.contains("secret-leak"));

        let invalid = probe_provider_endpoint("compatible", "ftp://invalid.local", None).await;
        assert!(!invalid.ok);
        assert_eq!(invalid.status, "invalid_url");
    }
}
