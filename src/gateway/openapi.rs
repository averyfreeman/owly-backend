//! OpenAPI 3.1.0 specification generator for the Owly Gateway HTTP, WebSocket, and SSE API.
//!
//! Exposed unauthenticated at `GET /api/openapi.json` and emitted on stdout by `owly openapi`
//! (and `owlyd openapi`) so downstream clients (`owly-web`, `owly-desktop`, `owly-mobile`) stay
//! contract-synchronized.

use axum::{Json, response::IntoResponse};
use serde_json::{Value, json};

mod operations;
mod streaming;

/// Build the canonical OpenAPI 3.1.0 document for the Owly Gateway.
pub fn openapi_document() -> Value {
    let mut doc = json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Owly Gateway API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Headless REST, WebSocket, and SSE API for the Owly autonomous agent runtime."
        },
        "servers": [
            { "url": "http://127.0.0.1:42617", "description": "Local default gateway" }
        ],
        "components": {
            "securitySchemes": {
                "bearerAuth": { "type": "http", "scheme": "bearer" },
                "sessionCookie": { "type": "apiKey", "in": "cookie", "name": "owly_session" },
                "pairingCode": { "type": "apiKey", "in": "header", "name": "X-Pairing-Code" }
            },
            "schemas": {
                "LoginRequest": {
                    "type": "object",
                    "properties": {
                        "ttl_secs": { "type": "integer", "default": 86400, "description": "Session lifetime in seconds (60..7776000)." },
                        "client": { "type": "string", "default": "client", "description": "Client label: cli, web, mobile-android, mobile-ios." }
                    }
                },
                "LoginResponse": {
                    "type": "object",
                    "required": ["paired", "token", "expires_at", "ttl_secs", "client"],
                    "properties": {
                        "paired": { "type": "boolean" },
                        "token": { "type": "string" },
                        "expires_at": { "type": "string", "format": "date-time" },
                        "ttl_secs": { "type": "integer" },
                        "client": { "type": "string" }
                    }
                },
                "SessionResponse": {
                    "type": "object",
                    "required": ["authenticated"],
                    "properties": {
                        "authenticated": { "type": "boolean" },
                        "expires_at": { "type": ["string", "null"], "format": "date-time" },
                        "ttl_secs": { "type": ["integer", "null"] },
                        "client": { "type": ["string", "null"] }
                    }
                },
                "ConversationMessage": {
                    "type": "object",
                    "required": ["role", "content"],
                    "properties": {
                        "role": { "type": "string", "enum": ["user", "assistant"] },
                        "content": { "type": "string" }
                    }
                },
                "ConversationThread": {
                    "type": "object",
                    "required": ["thread_id", "messages"],
                    "properties": {
                        "thread_id": { "type": "string" },
                        "messages": { "type": "array", "items": { "$ref": "#/components/schemas/ConversationMessage" } }
                    }
                },
                "ConversationHistory": {
                    "type": "object",
                    "required": ["history"],
                    "properties": {
                        "history": { "type": "array", "items": {
                            "type": "object",
                            "required": ["id", "title", "preview", "updated_at", "created_at", "message_count"],
                            "properties": {
                                "id": { "type": "string" },
                                "title": { "type": "string" },
                                "preview": { "type": "string" },
                                "updated_at": { "type": "string", "format": "date-time" },
                                "created_at": { "type": "string", "format": "date-time" },
                                "message_count": { "type": "integer", "minimum": 0 }
                            }
                        }}
                    }
                },
                "ChatRequest": {
                    "type": "object",
                    "required": ["message"],
                    "properties": {
                        "message": { "type": "string" },
                        "session_id": { "type": ["string", "null"], "description": "Resume a conversation session" },
                        "thread_id": { "type": ["string", "null"], "deprecated": true, "description": "Alias for session_id" },
                        "reasoning_effort": { "type": ["string", "null"], "enum": ["low", "medium", "high", "xhigh", null], "description": "Optional per-request reasoning effort override (clamped per model)" }
                    }
                },
                "ChatResponse": {
                    "type": "object",
                    "required": ["response", "model", "thread_id"],
                    "properties": {
                        "response": { "type": "string" },
                        "model": { "type": "string" },
                        "thread_id": { "type": "string", "description": "Session identifier to resume in future turns" },
                        "reasoning_effort": { "type": "string", "enum": ["low", "medium", "high", "xhigh"], "description": "Effective clamped reasoning effort used for the turn" }
                    }
                }
            }
        },
        "security": [{ "bearerAuth": [] }, { "sessionCookie": [] }],
        "paths": {
            "/health": {
                "get": {
                    "summary": "Liveness & pairing status",
                    "security": [],
                    "responses": { "200": { "description": "Gateway health status" } }
                }
            },
            "/pair": {
                "post": {
                    "summary": "Exchange one-time 6-digit pairing code for a persistent bearer token",
                    "security": [{ "pairingCode": [] }],
                    "responses": { "200": { "description": "Paired token returned" }, "403": { "description": "Invalid pairing code" } }
                }
            },
            "/api/auth/login": {
                "post": {
                    "summary": "Handshake login via X-Pairing-Code or Bearer token; returns scoped session token and Set-Cookie",
                    "security": [{ "pairingCode": [] }, { "bearerAuth": [] }],
                    "requestBody": { "content": { "application/json": { "schema": { "$ref": "#/components/schemas/LoginRequest" } } } },
                    "responses": { "200": { "description": "Session issued", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/LoginResponse" } } } } }
                }
            },
            "/api/auth/session": {
                "get": {
                    "summary": "Inspect current authenticated session",
                    "responses": { "200": { "description": "Session metadata", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/SessionResponse" } } } } }
                }
            },
            "/api/auth/logout": {
                "post": {
                    "summary": "Revoke active session token and clear session cookie",
                    "responses": { "200": { "description": "Logged out" } }
                }
            },
            "/api/openapi.json": {
                "get": {
                    "summary": "OpenAPI 3.1 specification document",
                    "security": [],
                    "responses": { "200": { "description": "OpenAPI JSON" } }
                }
            },
            "/api/status": { "get": { "summary": "Runtime & provider status", "responses": { "200": { "description": "Status JSON" } } } },
            "/api/chat": {
                "post": {
                    "summary": "Send a single-turn chat prompt to the agent",
                    "requestBody": { "required": true, "content": { "application/json": { "schema": { "$ref": "#/components/schemas/ChatRequest" } } } },
                    "responses": { "200": { "description": "Agent response", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/ChatResponse" } } } }, "400": { "description": "Invalid chat request" }, "401": { "$ref": "#/components/responses/Unauthorized" }, "404": { "description": "Session not found" } }
                }
            },
            "/ws/chat": {
                "get": {
                    "summary": "WebSocket bidirectional chat stream (auth via ?token=, Bearer header, or session cookie)",
                    "parameters": [{ "name": "token", "in": "query", "schema": { "type": "string" } }],
                    "responses": { "101": { "description": "Switching Protocols to WebSocket" } }
                }
            },
            "/api/events": {
                "get": {
                    "summary": "Opt-in SSE observability stream (pass ?observability=off to suppress)",
                    "parameters": [{ "name": "observability", "in": "query", "schema": { "type": "string", "enum": ["on", "off"] } }],
                    "responses": { "200": { "description": "text/event-stream" }, "204": { "description": "Observability stream disabled" } }
                }
            },
            "/api/history": { "get": { "summary": "List recent conversation threads", "responses": { "200": { "description": "History list", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/ConversationHistory" } } } }, "401": { "$ref": "#/components/responses/Unauthorized" } } } },
            "/api/session/{thread_id}": {
                "get": {
                    "summary": "Fetch messages for a specific thread",
                    "parameters": [{ "name": "thread_id", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": { "200": { "description": "Thread messages", "content": { "application/json": { "schema": { "$ref": "#/components/schemas/ConversationThread" } } } }, "401": { "$ref": "#/components/responses/Unauthorized" }, "404": { "description": "Session not found" } }
                }
            },
            "/api/memory": {
                "get": { "summary": "List memory entries", "responses": { "200": { "description": "Memory entries" } } },
                "post": { "summary": "Store a memory entry", "responses": { "200": { "description": "Stored" } } }
            },
            "/api/memory/{key}": {
                "delete": {
                    "summary": "Delete a memory entry by key",
                    "parameters": [{ "name": "key", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": { "200": { "description": "Deleted" } }
                }
            },
            "/api/cron": {
                "get": { "summary": "List scheduled jobs", "responses": { "200": { "description": "Cron jobs" } } },
                "post": { "summary": "Create a scheduled job", "responses": { "200": { "description": "Created" } } }
            },
            "/api/cron/{id}": {
                "delete": {
                    "summary": "Delete a scheduled job",
                    "parameters": [{ "name": "id", "in": "path", "required": true, "schema": { "type": "string" } }],
                    "responses": { "200": { "description": "Deleted" } }
                }
            },
            "/api/cost": { "get": { "summary": "Usage & cost summary", "responses": { "200": { "description": "Cost JSON" } } } },
            "/api/cost/timeline": { "get": { "summary": "Cost timeline series", "responses": { "200": { "description": "Timeline JSON" } } } },
            "/api/config": {
                "get": { "summary": "Get sanitized runtime config", "responses": { "200": { "description": "Config JSON" } } },
                "put": { "summary": "Update runtime config", "responses": { "200": { "description": "Updated" } } }
            }
        }
    });
    operations::extend_document(&mut doc);
    streaming::extend_document(&mut doc);
    doc
}

/// `GET /api/openapi.json` — Serve the OpenAPI 3.1 specification.
pub async fn handle_openapi_json() -> impl IntoResponse {
    Json(openapi_document())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retired_channel_webhooks_are_absent_from_the_product_contract() {
        let spec = openapi_document();
        for path in ["/linq", "/wati"] {
            assert!(
                spec["paths"].get(path).is_none(),
                "{path} remains in the contract"
            );
        }
    }

    #[test]
    fn publishes_the_read_only_office_profile() {
        let doc = openapi_document();
        assert_eq!(
            doc["paths"]["/api/profiles"]["get"]["operationId"],
            "listSkillProfiles"
        );
        assert_eq!(
            doc["paths"]["/api/profiles/{profile_id}"]["get"]["operationId"],
            "getSkillProfile"
        );
    }

    #[test]
    fn publishes_revisioned_memory_settings() {
        let doc = openapi_document();
        let path = &doc["paths"]["/api/settings/memory"];
        assert_eq!(path["get"]["operationId"], "getMemorySettings");
        assert_eq!(path["patch"]["operationId"], "updateMemorySettings");
        assert!(path["patch"]["responses"]["409"].is_object());
    }

    #[test]
    fn openapi_document_contains_core_and_auth_paths() {
        let doc = openapi_document();
        assert_eq!(doc["openapi"], "3.1.0");
        let paths = doc["paths"].as_object().expect("paths must be object");
        for required in [
            "/health",
            "/pair",
            "/api/auth/login",
            "/api/auth/session",
            "/api/auth/logout",
            "/api/openapi.json",
            "/api/chat",
            "/ws/chat",
            "/ws/chat/stream",
            "/api/events",
        ] {
            assert!(
                paths.contains_key(required),
                "missing OpenAPI path {required}"
            );
        }
    }
}

#[cfg(test)]
mod route_contract_tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet, HashSet};

    #[test]
    fn published_operations_track_the_gateway_router() {
        let router = include_str!("mod.rs");
        let shared_router = include_str!("shared.rs");
        let methods = "get|post|put|patch|delete|head|options";
        let declaration = regex::Regex::new(&format!(
            r#"\.route\(\s*"([^"]+)"\s*,\s*({methods})\([^()]*\)((?:\s*\.(?:{methods})\([^()]*\))*)"#
        ))
        .unwrap();
        let chained = regex::Regex::new(&format!(r"\.({methods})\(")).unwrap();
        let mut mounted = declaration
            .captures_iter(router)
            .flat_map(|route| {
                let path = route[1].replace("{*", "{");
                let mut operations = vec![(path.clone(), route[2].to_owned())];
                operations.extend(
                    chained
                        .captures_iter(&route[3])
                        .map(|method| (path.clone(), method[1].to_owned())),
                );
                operations
            })
            .collect::<BTreeSet<_>>();

        let constants = regex::Regex::new(r#"const ([A-Z_]+): &str = "([^"]+)";"#)
            .unwrap()
            .captures_iter(shared_router)
            .map(|capture| (capture[1].to_owned(), capture[2].to_owned()))
            .collect::<BTreeMap<_, _>>();
        let shared_declaration =
            regex::Regex::new(&format!(r#"\.route\(\s*([A-Z_]+)\s*,\s*({methods})\("#)).unwrap();
        let shared_chained = regex::Regex::new(&format!(r"\)\s*\.({methods})\(")).unwrap();
        for route in shared_declaration.captures_iter(shared_router) {
            let path = constants
                .get(&route[1])
                .unwrap_or_else(|| panic!("missing path constant {}", &route[1]));
            mounted.insert((path.clone(), route[2].to_owned()));
            let line = shared_router[route.get(0).unwrap().end()..]
                .lines()
                .next()
                .unwrap_or_default();
            for method in shared_chained.captures_iter(line) {
                mounted.insert((path.clone(), method[1].to_owned()));
            }
        }

        let doc = openapi_document();
        let mut published = BTreeSet::new();
        let mut operation_ids = HashSet::new();
        for (path, operations) in doc["paths"].as_object().unwrap() {
            for (method, operation) in operations.as_object().unwrap() {
                if !methods.split('|').any(|value| value == method) {
                    continue;
                }
                published.insert((path.clone(), method.clone()));
                let id = operation["operationId"]
                    .as_str()
                    .unwrap_or_else(|| panic!("missing operationId for {method} {path}"));
                assert!(operation_ids.insert(id), "duplicate operationId {id}");
            }
        }
        assert!(
            !mounted.is_empty(),
            "no gateway route registrations detected"
        );
        assert_eq!(
            published, mounted,
            "the gateway router and the OpenAPI contract disagree"
        );
    }
}
