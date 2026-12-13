use serde_json::{Value, json};

type ExistingOperation = (&'static str, &'static str, &'static str);

const EXISTING: &[ExistingOperation] = &[
    ("/health", "get", "getGatewayHealth"),
    ("/pair", "post", "pairLegacyDevice"),
    ("/api/auth/login", "post", "loginGatewaySession"),
    ("/api/auth/session", "get", "getGatewaySession"),
    ("/api/auth/logout", "post", "logoutGatewaySession"),
    ("/api/openapi.json", "get", "getGatewayOpenApi"),
    ("/api/status", "get", "getGatewayStatus"),
    ("/api/chat", "post", "sendChatMessage"),
    ("/ws/chat", "get", "connectChatStream"),
    ("/api/events", "get", "subscribeGatewayEvents"),
    ("/api/history", "get", "listConversationHistory"),
    ("/api/session/{thread_id}", "get", "getConversationThread"),
    ("/api/memory", "get", "listMemoryEntries"),
    ("/api/memory", "post", "storeMemoryEntry"),
    ("/api/memory/{key}", "delete", "deleteMemoryEntry"),
    ("/api/cron", "get", "listScheduledJobs"),
    ("/api/cron", "post", "createScheduledJob"),
    ("/api/cron/{id}", "delete", "deleteScheduledJob"),
    ("/api/cost", "get", "getCostSummary"),
    ("/api/cost/timeline", "get", "getCostTimeline"),
    ("/api/config", "get", "getRuntimeConfiguration"),
    ("/api/config", "put", "replaceRuntimeConfiguration"),
];

pub(super) fn extend_document(document: &mut Value) {
    extend_owner_operations(document);
    let paths = &mut document["paths"];
    for &(path, method, id) in EXISTING {
        paths[path][method]["operationId"] = json!(id);
    }

    paths["/metrics"]["get"] = json!({
        "operationId": "getPrometheusMetrics",
        "summary": "Fetch Prometheus metrics",
        "security": [],
        "responses": { "200": text_response("Prometheus exposition") }
    });
    paths["/_app/{path}"]["get"] = json!({
        "operationId": "getRetiredUiAsset",
        "summary": "Report that the gateway no longer serves embedded UI assets",
        "deprecated": true,
        "security": [],
        "parameters": [path_parameter("path")],
        "responses": { "404": text_response("Embedded UI asset is unavailable") }
    });

    for (path, id, summary) in [
        (
            "/api/models/pricing",
            "getModelPricing",
            "Get model and override price data",
        ),
        (
            "/api/tools",
            "listAgentTools",
            "List tool names and parameter schemas",
        ),
        (
            "/api/providers",
            "listInferenceProviders",
            "List approved inference providers, status and setup capabilities",
        ),
        (
            "/api/channels",
            "listMessagingChannels",
            "List supported messaging channels and configuration status",
        ),
        (
            "/api/host/capabilities",
            "listHostCapabilities",
            "List local host capabilities available on this daemon host",
        ),
        (
            "/api/skills",
            "listSkills",
            "List skills discoverable in the current runtime workspace",
        ),
        (
            "/api/logs",
            "getDaemonLogs",
            "Read recent local daemon logs and structured runtime trace events",
        ),
        (
            "/api/cli-tools",
            "listCliTools",
            "List discovered CLI executables",
        ),
        (
            "/api/health",
            "getComponentHealth",
            "Get the runtime component health snapshot",
        ),
    ] {
        paths[path]["get"] = json!({
            "operationId": id, "summary": summary,
            "responses": { "200": { "description": summary }, "401": { "$ref": "#/components/responses/Unauthorized" } }
        });
    }
    paths["/api/logs"]["get"]["parameters"] = json!([
        {
            "name": "limit",
            "in": "query",
            "schema": { "type": "integer", "default": 200, "minimum": 1, "maximum": 1000 }
        },
        {
            "name": "level",
            "in": "query",
            "description": "Filter logs by severity level (debug, info, warn, error)",
            "schema": { "type": "string", "enum": ["debug", "info", "warn", "error"] }
        },
        {
            "name": "source",
            "in": "query",
            "description": "Filter logs by origin or source (daemon, runtime_trace, or component name)",
            "schema": { "type": "string" }
        }
    ]);
    for (method, id) in [("get", "inspectDiagnostics"), ("post", "runDiagnostics")] {
        paths["/api/doctor"][method] = json!({
            "operationId": id, "summary": "Run daemon diagnostics and report findings",
            "responses": { "200": { "description": "Diagnostic results and summary" }, "401": { "$ref": "#/components/responses/Unauthorized" } }
        });
    }
    paths["/api/models/catalog/reload"]["post"] = json!({
        "operationId": "reloadModelCatalog", "summary": "Reload the daemon model catalog",
        "security": [{"bearerAuth": []}],
        "responses": {
            "200": { "description": "Catalog reloaded" },
            "400": { "description": "Invalid catalog; previous data retained" },
            "401": { "$ref": "#/components/responses/Unauthorized" }
        }
    });
    extend_openai_api_credential_operations(paths);
    extend_codex_operations(paths);
    extend_channel_operations(paths);

    let summary = json!({
        "type": "object",
        "required": ["id", "name", "platform"],
        "properties": {"id": {"type": "string"}, "name": {"type": "string"}, "platform": {"type": "string"}}
    });
    let preview = json!({
        "allOf": [summary.clone(), {
            "type": "object",
            "required": ["catalog_revision", "host_supported", "ready", "skills"],
            "properties": {
                "catalog_revision": {"type": "string"},
                "host_supported": {"type": "boolean"},
                "ready": {"type": "boolean"},
                "domains": {"type": "array", "items": {"type": "string"}},
                "example": {"type": "string"},
                "inventory_count": {"type": "integer", "minimum": 0, "description": "Skills indexed in the source domains, including candidates awaiting review"},
                "source_revision": {"type": "string", "description": "Pinned Claude-Skills source commit"},
                "skills": {"type": "array", "items": {
                    "type": "object", "required": ["id", "status"], "properties": {
                        "id": {"type": "string"},
                        "status": {"enum": ["ready", "missing", "invalid", "changed", "app_missing"]},
                        "optional": {"type": "boolean"},
                        "guidance": {"type": "string", "description": "Inline reviewed guidance for a portable domain skill"}
                    }
                }}
            }
        }]
    });
    paths["/api/profiles"]["get"] = json!({
        "operationId": "listSkillProfiles",
        "summary": "List reviewed skill profiles on the local daemon",
        "responses": {
            "200": json_response("Skill profile catalog", json!({
                "type": "object", "required": ["profiles"],
                "properties": {"profiles": {"type": "array", "items": summary}}
            })),
            "401": {"$ref": "#/components/responses/Unauthorized"}
        }
    });
    paths["/api/profiles/{profile_id}"]["get"] = json!({
        "operationId": "getSkillProfile",
        "summary": "Preview a profile and its reviewed skill scope",
        "parameters": [path_parameter("profile_id")],
        "responses": {
            "200": json_response("Read-only skill scope and pinned catalog revision", preview),
            "401": {"$ref": "#/components/responses/Unauthorized"},
            "404": {"description": "Unknown profile"},
            "500": {"description": "Profile preview failed"}
        }
    });

    paths["/api/profiles/{profile_id}/conversations"]["post"] = json!({
        "operationId": "startSkillProfileConversation",
        "summary": "Reserve a new local conversation pinned to the reviewed profile revision",
        "parameters": [path_parameter("profile_id")],
        "responses": {
            "201": json_response("New thread ID and profile revision", json!({
                "type": "object", "required": ["thread_id", "profile_id", "catalog_revision"],
                "properties": {
                    "thread_id": {"type": "string"},
                    "profile_id": {"type": "string"},
                    "catalog_revision": {"type": "string"}
                }
            })),
            "401": {"$ref": "#/components/responses/Unauthorized"},
            "404": {"description": "Unknown profile"},
            "409": {"description": "The reviewed packages are missing, changed, or unavailable on this platform"},
            "500": {"description": "Unable to persist the conversation pin"}
        }
    });
    paths["/api/chat"]["post"]["responses"]["409"] = json!({
        "description": "The conversation’s pinned skill catalog is unavailable"
    });

    let memory_settings = json!({
        "type": "object",
        "required": ["configured_backend", "running_backend", "backend_options", "backend_availability", "revision", "restart_required"],
        "properties": {
            "configured_backend": {"type": "string"},
            "running_backend": {"type": "string"},
            "backend_options": {"type": "array", "items": {"type": "string"}},
            "backend_availability": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["key", "available"],
                    "properties": {
                        "key": {"type": "string"},
                        "available": {"type": "boolean"},
                        "reason": {"type": "string"}
                    }
                }
            },
            "revision": {"type": "string", "description": "Revision of the stored backend selection"},
            "restart_required": {"type": "boolean"}
        }
    });
    paths["/api/settings/memory"] = json!({
        "get": {
            "operationId": "getMemorySettings",
            "summary": "Read the local daemon’s Memory backend settings",
            "responses": {
                "200": json_response("Memory settings", memory_settings.clone()),
                "401": {"$ref": "#/components/responses/Unauthorized"},
                "500": {"description": "Configuration is unavailable"}
            }
        },
        "patch": {
            "operationId": "updateMemorySettings",
            "summary": "Update the stored Memory backend with a revision check",
            "requestBody": {"required": true, "content": {"application/json": {"schema": {
                "type": "object", "additionalProperties": false, "required": ["revision", "backend"],
                "properties": {"revision": {"type": "string"}, "backend": {"type": "string"}}
            }}}},
            "responses": {
                "200": json_response("Saved Memory settings", memory_settings),
                "400": {"description": "Backend choice is unavailable"},
                "401": {"$ref": "#/components/responses/Unauthorized"},
                "409": {"description": "Configuration changed since read"},
                "415": {"description": "Expected application/json"},
                "422": {"description": "Invalid Memory settings request"},
                "500": {"description": "Configuration could not be saved"}
            }
        }
    });

    paths["/api/config"]["get"]["responses"]["200"] = json_response(
        "Sanitized TOML wrapped in JSON",
        json!({ "type": "object", "required": ["format", "content"], "properties": {
            "format": { "type": "string", "const": "toml" },
            "content": { "type": "string" }
        }}),
    );
    paths["/api/config"]["put"]["requestBody"] = json!({
        "required": true,
        "content": {"text/plain": {"schema": {"type": "string", "description": "Complete TOML configuration"}}}
    });
    paths["/api/config"]["put"]["responses"] = json!({
        "200": json_response("Config saved", json!({
            "type": "object", "required": ["status", "restart_required"],
            "properties": { "status": { "type": "string", "const": "ok" }, "restart_required": { "type": "boolean" } }
        })),
        "400": {"description": "Invalid TOML or configuration"},
        "401": {"$ref": "#/components/responses/Unauthorized"}
    });
    paths["/api/config/schema"]["get"] = json!({
        "operationId": "getRuntimeConfigurationSchema",
        "summary": "Read live configuration schema metadata, active providers, restart-required sections, host path suggestions, and masked config JSON",
        "responses": {
            "200": json_response("Configuration schema and masked live config", json!({
                "type": "object",
                "required": [
                    "schema_version",
                    "supported_providers",
                    "restart_required_sections",
                    "restart_required_root_keys",
                    "path_suggestions",
                    "config_json"
                ],
                "properties": {
                    "schema_version": { "type": "string", "const": "owly.config_schema.v1" },
                    "supported_providers": { "type": "array", "items": { "type": "object" } },
                    "restart_required_sections": { "type": "array", "items": { "type": "string" } },
                    "restart_required_root_keys": { "type": "array", "items": { "type": "string" } },
                    "path_suggestions": {
                        "type": "object",
                        "properties": {
                            "workspace_dir": { "type": "string" },
                            "config_path": { "type": "string" },
                            "config_dir": { "type": "string" },
                            "skills_dir": { "type": "string" },
                            "runtime_trace_path": { "type": "string" },
                            "audit_log_path": { "type": "string" },
                            "estop_state_file": { "type": "string" }
                        }
                    },
                    "config_json": { "type": "object" }
                }
            })),
            "401": {"$ref": "#/components/responses/Unauthorized"}
        }
    });

    document["components"]["responses"]["Unauthorized"] =
        json!({"description": "Authentication required"});
    let schemas = &mut document["components"]["schemas"];
    schemas["ConversationThread"]["properties"]["skill_profile"] = json!({
        "type": "object", "required": ["id", "catalog_revision"],
        "properties": {
            "id": {"type": "string"},
            "name": {"type": "string"},
            "catalog_revision": {"type": "string"}
        },
        "description": "Present on local conversations pinned to a reviewed skill profile"
    });
    for schema in ["LoginResponse", "SessionResponse"] {
        schemas[schema]["properties"]["employee_id"] = json!({
            "type": "string", "format": "uuid", "description": "Present for a shared employee session"
        });
    }
    schemas["CodexAuthorizationFlow"] = json!({
        "type": "object",
        "required": ["id", "status"],
        "properties": {
            "id": { "type": "string" },
            "status": { "type": "string", "enum": ["pending", "success", "error", "expired", "cancelled"] },
            "verification_uri": { "type": "string", "format": "uri" },
            "user_code": { "type": "string" },
            "expires_at": { "type": "string", "format": "date-time" },
            "error": { "type": "string" }
        }
    });
    schemas["OpenAiApiCredentialRequest"] = json!({
        "type": "object",
        "required": ["api_key"],
        "additionalProperties": false,
        "properties": {
            "api_key": { "type": "string", "minLength": 1, "writeOnly": true }
        }
    });
    schemas["OpenAiApiCredentialStatus"] = json!({
        "type": "object",
        "required": ["configured", "source", "selected", "stored"],
        "properties": {
            "configured": { "type": "boolean" },
            "source": { "type": "string", "enum": ["none", "config", "environment"] },
            "selected": { "type": "boolean", "description": "Whether OpenAI API-key authentication is the configured default provider" },
            "stored": { "type": "boolean", "description": "Whether an OpenAI credential is stored in Owly configuration and can be removed here" },
            "restart_required": { "type": "boolean" }
        }
    });
    schemas["OpenAiApiCredentialVerification"] = json!({
        "type": "object",
        "required": ["status", "source", "selected"],
        "properties": {
            "status": { "type": "string", "enum": ["not_configured", "verified", "invalid_credential", "insufficient_permissions", "unavailable"] },
            "source": { "type": "string", "enum": ["none", "config", "environment"] },
            "selected": { "type": "boolean" }
        }
    });
    schemas["ProviderConfigUpdateRequest"] = json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "api_url": { "type": ["string", "null"], "description": "Custom endpoint base URL (http:// or https://)" },
            "model": { "type": ["string", "null"], "description": "Default model identifier for this provider" },
            "api_key": { "type": ["string", "null"], "writeOnly": true, "description": "Optional API key (encrypted at rest when secrets.encrypt is enabled)" },
            "clear_api_key": { "type": "boolean", "default": false },
            "set_as_default": { "type": "boolean", "default": true }
        }
    });
    schemas["ProviderConfigUpdateResponse"] = json!({
        "type": "object",
        "required": ["status", "provider_id", "api_url", "api_key_configured", "restart_required"],
        "properties": {
            "status": { "type": "string", "const": "ok" },
            "provider_id": { "type": "string", "enum": ["openrouter", "gemini", "compatible"] },
            "default_provider": { "type": ["string", "null"] },
            "api_url": { "type": "string" },
            "model": { "type": ["string", "null"] },
            "api_key_configured": { "type": "boolean" },
            "restart_required": { "type": "boolean" }
        }
    });
    schemas["ProviderTestRequest"] = json!({
        "type": "object",
        "required": ["provider_id"],
        "additionalProperties": false,
        "properties": {
            "provider_id": { "type": "string", "enum": ["openai-api", "openrouter", "gemini", "compatible"] },
            "api_url": { "type": ["string", "null"] },
            "api_key": { "type": ["string", "null"], "writeOnly": true },
            "model": { "type": ["string", "null"] }
        }
    });
    schemas["ProviderTestResult"] = json!({
        "type": "object",
        "required": ["ok", "status", "provider_id", "endpoint", "latency_ms", "model_count", "sample_models", "message"],
        "properties": {
            "ok": { "type": "boolean" },
            "status": { "type": "string", "enum": ["reachable", "unauthorized", "forbidden", "not_found", "unreachable", "invalid_url"] },
            "provider_id": { "type": "string" },
            "endpoint": { "type": "string" },
            "http_status": { "type": "integer" },
            "latency_ms": { "type": "integer", "minimum": 0 },
            "model_count": { "type": "integer", "minimum": 0 },
            "sample_models": { "type": "array", "items": { "type": "string" } },
            "message": { "type": "string" }
        }
    });
}

fn extend_openai_api_credential_operations(paths: &mut Value) {
    let path = "/api/providers/openai-api/credential";
    let security = || json!([{ "bearerAuth": [] }, { "ownerBearerAuth": [] }]);
    let status = json!({ "$ref": "#/components/schemas/OpenAiApiCredentialStatus" });
    paths[path]["get"] = json!({
        "operationId": "getOpenAiApiCredentialStatus",
        "summary": "Read OpenAI API credential source without returning the key",
        "security": security(),
        "responses": {
            "200": json_response("Credential presence and source", status.clone()),
            "401": { "$ref": "#/components/responses/Unauthorized" }
        }
    });
    paths[path]["put"] = json!({
        "operationId": "saveOpenAiApiCredential",
        "summary": "Save an OpenAI API key without changing provider selection",
        "security": security(),
        "requestBody": { "required": true, "content": { "application/json": { "schema": { "$ref": "#/components/schemas/OpenAiApiCredentialRequest" } } } },
        "responses": {
            "200": json_response("Credential saved; the key is never returned", status.clone()),
            "400": { "description": "An API key is required" },
            "401": { "$ref": "#/components/responses/Unauthorized" }
        }
    });
    paths[path]["delete"] = json!({
        "operationId": "deleteOpenAiApiCredential",
        "summary": "Remove the OpenAI API key stored in Owly configuration",
        "security": security(),
        "responses": {
            "200": json_response("Stored credential removed; environment credentials may remain", status),
            "401": { "$ref": "#/components/responses/Unauthorized" }
        }
    });
    paths["/api/providers/openai-api/credential/verify"]["post"] = json!({
        "operationId": "verifyOpenAiApiCredential",
        "summary": "Verify the configured OpenAI API key using the non-inference models endpoint",
        "security": security(),
        "responses": {
            "200": json_response("Credential verification state", json!({ "$ref": "#/components/schemas/OpenAiApiCredentialVerification" })),
            "401": { "$ref": "#/components/responses/Unauthorized" }
        }
    });
    paths["/api/providers/{provider_id}/config"]["put"] = json!({
        "operationId": "configureInferenceProvider",
        "summary": "Configure OpenRouter, Google Gemini / Vertex AI, or Local/Custom OpenAI-compatible endpoint settings",
        "security": security(),
        "parameters": [path_parameter("provider_id")],
        "requestBody": { "required": true, "content": { "application/json": { "schema": { "$ref": "#/components/schemas/ProviderConfigUpdateRequest" } } } },
        "responses": {
            "200": json_response("Provider configuration saved", json!({ "$ref": "#/components/schemas/ProviderConfigUpdateResponse" })),
            "400": { "description": "Invalid endpoint URL or configuration" },
            "401": { "$ref": "#/components/responses/Unauthorized" },
            "404": { "description": "Provider does not support generic endpoint configuration" }
        }
    });
    paths["/api/providers/test"]["post"] = json!({
        "operationId": "testInferenceProviderEndpoint",
        "summary": "Probe a provider endpoint (/models) with bounded timeout to verify reachability and credentials",
        "security": security(),
        "requestBody": { "required": true, "content": { "application/json": { "schema": { "$ref": "#/components/schemas/ProviderTestRequest" } } } },
        "responses": {
            "200": json_response("Endpoint probe outcome", json!({ "$ref": "#/components/schemas/ProviderTestResult" })),
            "400": { "description": "Unsupported provider or invalid request" },
            "401": { "$ref": "#/components/responses/Unauthorized" }
        }
    });
}

fn extend_codex_operations(paths: &mut Value) {
    let flow_schema = json!({"$ref": "#/components/schemas/CodexAuthorizationFlow"});
    let start = "/api/providers/openai-codex/oauth";
    let flow = "/api/providers/openai-codex/oauth/{id}";
    paths[start]["post"] = json!({
        "operationId": "startCodexAuthorization", "summary": "Start Codex device authorization",
        "security": [{"bearerAuth": []}, {"ownerBearerAuth": []}],
        "responses": {
            "200": json_response("Authorization details", flow_schema.clone()),
            "401": {"$ref": "#/components/responses/Unauthorized"},
            "404": {"description": "Authorization setup unavailable"},
            "502": {"description": "Provider authorization endpoint failed"}
        }
    });
    for (method, id, summary) in [
        (
            "get",
            "getCodexAuthorization",
            "Inspect Codex authorization",
        ),
        (
            "delete",
            "cancelCodexAuthorization",
            "Cancel Codex authorization",
        ),
    ] {
        paths[flow][method] = json!({
            "operationId": id, "summary": summary,
            "security": [{"bearerAuth": []}, {"ownerBearerAuth": []}],
            "parameters": [path_parameter("id")],
            "responses": {
                "200": json_response("Authorization progress", flow_schema.clone()),
                "401": {"$ref": "#/components/responses/Unauthorized"},
                "404": {"description": "Authorization unavailable"}
            }
        });
    }
    paths["/api/providers/openai-codex/models"]["get"] = json!({
        "operationId": "listCodexModels", "summary": "List available Codex models and recommendation source",
        "security": [{"bearerAuth": []}, {"ownerBearerAuth": []}],
        "responses": { "200": {"description": "Models and selection state"}, "401": {"$ref": "#/components/responses/Unauthorized"} }
    });
    paths["/api/providers/openai-codex/model"]["post"] = json!({
        "operationId": "selectCodexModel", "summary": "Apply an authorized Codex model and default reasoning effort selection",
        "security": [{"bearerAuth": []}, {"ownerBearerAuth": []}],
        "requestBody": { "required": true, "content": { "application/json": { "schema": {
            "type": "object", "required": ["model"], "additionalProperties": false, "properties": {
                "model": {"type": "string"},
                "use_as_default": {"type": "boolean", "default": false},
                "reasoning_effort": {"type": ["string", "null"], "enum": ["low", "medium", "high", "xhigh", null]}
            }
        }}}},
        "responses": { "200": {"description": "Model selection saved"}, "400": {"description": "Invalid selection"}, "401": {"$ref": "#/components/responses/Unauthorized"} }
    });
    paths["/api/providers/openai-codex/usage"]["get"] = json!({
        "operationId": "getCodexUsage",
        "summary": "Read live Codex subscription usage windows, earned reset credits, and auto-apply reset policy",
        "security": [{"bearerAuth": []}, {"ownerBearerAuth": []}],
        "responses": {
            "200": {"description": "Codex subscription usage, reset credits, and policy"},
            "401": {"$ref": "#/components/responses/Unauthorized"}
        }
    });
    paths["/api/providers/openai-codex/reset-policy"]["patch"] = json!({
        "operationId": "updateCodexResetPolicy",
        "summary": "Update agent auto-apply reset opt-in and custom remaining-quota percentage threshold (1-100%)",
        "security": [{"bearerAuth": []}, {"ownerBearerAuth": []}],
        "requestBody": { "required": true, "content": { "application/json": { "schema": {
            "type": "object",
            "required": ["allow_agent_auto_apply_reset", "auto_apply_remaining_threshold_percent"],
            "additionalProperties": false,
            "properties": {
                "allow_agent_auto_apply_reset": {"type": "boolean"},
                "auto_apply_remaining_threshold_percent": {"type": "integer", "minimum": 1, "maximum": 100}
            }
        }}}},
        "responses": {
            "200": {"description": "Updated reset policy"},
            "400": {"description": "Invalid threshold"},
            "401": {"$ref": "#/components/responses/Unauthorized"}
        }
    });
    paths["/api/providers/openai-codex/resets/apply"]["post"] = json!({
        "operationId": "applyCodexResetCredit",
        "summary": "Redeem an earned Codex subscription rate-limit reset credit",
        "security": [{"bearerAuth": []}, {"ownerBearerAuth": []}],
        "requestBody": { "required": false, "content": { "application/json": { "schema": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "credit_id": {"type": ["string", "null"]},
                "idempotency_key": {"type": ["string", "null"]}
            }
        }}}},
        "responses": {
            "200": {"description": "Reset credit redemption outcome and refreshed usage"},
            "401": {"$ref": "#/components/responses/Unauthorized"},
            "502": {"description": "Codex App Server unavailable or reset redemption failed"}
        }
    });
}

fn extend_owner_operations(document: &mut Value) {
    let components = &mut document["components"];
    components["securitySchemes"]["ownerBearerAuth"] = json!({
        "type": "http",
        "scheme": "bearer",
        "description": "Short-lived host-owner settings token issued through local owlyd control."
    });
    components["schemas"]["OwnerCodeExchangeRequest"] = json!({
        "type": "object",
        "required": ["code"],
        "additionalProperties": false,
        "properties": { "code": { "type": "string", "minLength": 1, "maxLength": 64 } }
    });
    components["schemas"]["OwnerSessionResponse"] = json!({
        "type": "object",
        "required": ["access_token", "expires_at"],
        "properties": {
            "access_token": { "type": "string" },
            "expires_at": { "type": "string", "format": "date-time" }
        }
    });
    let paths = &mut document["paths"];
    paths["/api/auth/owner/exchange"]["post"] = json!({
        "operationId": "exchangeHostOwnerCode",
        "summary": "Exchange a local host-owner code for a short-lived settings token",
        "security": [],
        "requestBody": { "required": true, "content": { "application/json": { "schema": { "$ref": "#/components/schemas/OwnerCodeExchangeRequest" } } } },
        "responses": {
            "200": json_response("Owner settings session", json!({"$ref":"#/components/schemas/OwnerSessionResponse"})),
            "401": { "description": "Owner code is invalid, expired, or already exchanged" }
        }
    });
    paths["/api/auth/owner/session"]["get"] = json!({
        "operationId": "getHostOwnerSession",
        "summary": "Check a short-lived host-owner settings session",
        "security": [{ "ownerBearerAuth": [] }],
        "responses": { "200": { "description": "Owner settings session is active" }, "401": { "$ref": "#/components/responses/Unauthorized" } }
    });
    paths["/api/auth/owner/logout"]["post"] = json!({
        "operationId": "logoutHostOwnerSession",
        "summary": "Revoke a host-owner settings session",
        "security": [{ "ownerBearerAuth": [] }],
        "responses": { "200": { "description": "Owner settings session revoked" }, "401": { "$ref": "#/components/responses/Unauthorized" } }
    });
}

fn extend_channel_operations(paths: &mut Value) {
    paths["/webhook"]["post"] = json!({
        "operationId": "sendWebhookMessage", "summary": "Send a gateway webhook message",
        "security": [{"bearerAuth": []}],
        "requestBody": {"required": true, "content": {"application/json": {"schema": {
            "type": "object", "required": ["message"], "properties": {"message": {"type": "string"}}
        }}}},
        "responses": {"200": {"description": "Webhook response"}, "401": {"$ref": "#/components/responses/Unauthorized"}}
    });
    paths["/api/triage"]["post"] = json!({
        "operationId": "triagePrompt",
        "summary": "Run 3-tier prompt triage, smart role selection, verbatim partial omission, and chain planning",
        "requestBody": {"required": true, "content": {"application/json": {"schema": {
            "type": "object",
            "required": ["prompt"],
            "properties": {
                "prompt": {"type": "string"},
                "role_mode": {"type": "string", "default": "any"},
                "preferred_focus": {"type": ["string", "null"]},
                "disabled_cut_ids": {"type": "array", "items": {"type": "string"}}
            }
        }}}},
        "responses": {
            "200": {"description": "Structured triage decision and suggested execution chain (owly.handoff.batch.v1)"},
            "400": {"description": "Empty or invalid prompt"},
            "401": {"$ref": "#/components/responses/Unauthorized"}
        }
    });
    paths["/api/skills/catalog/reindex"]["post"] = json!({
        "operationId": "reindexSkillCatalog",
        "summary": "Index a SKILL.md catalog directory into embedded SQLite FTS5 + optional MRL vector embeddings",
        "requestBody": {"required": true, "content": {"application/json": {"schema": {
            "type": "object",
            "properties": {
                "catalog_dir": {"type": ["string", "null"]},
                "ecosystem": {"type": "string", "default": "alirezarezvani"},
                "license": {"type": "string", "default": "MIT"},
                "embedding_base_url": {"type": ["string", "null"]},
                "embedding_model": {"type": ["string", "null"]},
                "embedding_dims": {"type": ["integer", "null"]}
            }
        }}}},
        "responses": {
            "200": {"description": "Catalog indexing statistics"},
            "400": {"description": "Catalog directory not found"},
            "401": {"$ref": "#/components/responses/Unauthorized"}
        }
    });
    paths["/api/work-product"]["post"] = json!({
        "operationId": "buildWorkProductManifest",
        "summary": "Deterministically compile an owly.work_product.v1 delivery packet and changelog from observed step events",
        "requestBody": {"required": true, "content": {"application/json": {"schema": {
            "type": "object",
            "required": ["steps"],
            "properties": {
                "steps": {"type": "array", "items": {"type": "object"}}
            }
        }}}},
        "responses": {
            "200": {"description": "Deterministic Work Product manifest and activity changelog"},
            "401": {"$ref": "#/components/responses/Unauthorized"}
        }
    });
}

fn text_response(description: &str) -> Value {
    json!({"description": description, "content": {"text/plain": {"schema": {"type": "string"}}}})
}

fn json_response(description: &str, schema: Value) -> Value {
    json!({"description": description, "content": {"application/json": {"schema": schema}}})
}

fn path_parameter(name: &str) -> Value {
    json!({"name": name, "in": "path", "required": true, "schema": {"type": "string"}})
}

fn query_string(name: &str) -> Value {
    json!({"name": name, "in": "query", "schema": {"type": "string"}})
}
