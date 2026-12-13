//! Approved inference provider catalog surfaced by `/api/providers`.

use crate::config::Config;
use serde::Serialize;

pub const OPENROUTER_DEFAULT_ENDPOINT: &str = "https://openrouter.ai/api/v1";
pub const GEMINI_DEFAULT_ENDPOINT: &str = "https://generativelanguage.googleapis.com/v1beta";
pub const COMPATIBLE_DEFAULT_ENDPOINT: &str = "http://127.0.0.1:8080/v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderStatus {
    Available,
    Active,
}

#[derive(Debug, Clone, Serialize)]
pub struct InferenceProviderView {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub status: ProviderStatus,
    pub connected: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup_capability: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_endpoint: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_endpoint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_model: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configured_model: Option<String>,
    pub requires_api_key: bool,
    pub api_key_configured: bool,
}

fn non_empty_trimmed(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
}

fn env_non_empty(names: &[&str]) -> bool {
    names.iter().any(|name| {
        crate::environment::var(name)
            .ok()
            .is_some_and(|value| !value.trim().is_empty())
    })
}

/// Build the live status view of all active inference providers.
///
/// Note: `anthropic` is intentionally shelved from active catalog listings while
/// `src/providers/anthropic.rs` remains dormant in the codebase.
pub fn list_inference_providers(
    config: &Config,
    codex_connected: bool,
) -> Vec<InferenceProviderView> {
    let default_provider = config.default_provider.as_deref().unwrap_or("").trim();
    let canonical = crate::providers::canonical_provider_name(default_provider);
    let custom_url_from_provider = default_provider
        .strip_prefix("custom:")
        .or_else(|| default_provider.strip_prefix("anthropic-custom:"))
        .and_then(|value| non_empty_trimmed(Some(value)));
    let configured_api_url = non_empty_trimmed(config.api_url.as_deref());
    let configured_api_key = non_empty_trimmed(config.api_key.as_deref()).is_some();
    let configured_model = non_empty_trimmed(config.default_model.as_deref());

    let openai_status = crate::gateway::openai_api::status(config);
    let openai_configured = openai_status.configured;

    let openrouter_selected = canonical == "openrouter"
        || custom_url_from_provider
            .as_deref()
            .is_some_and(|url| url.contains("openrouter.ai"))
        || (canonical == "compatible"
            && configured_api_url
                .as_deref()
                .is_some_and(|url| url.contains("openrouter.ai")));
    let openrouter_key_configured =
        env_non_empty(&["OPENROUTER_API_KEY"]) || (openrouter_selected && configured_api_key);
    let openrouter_configured = openrouter_selected || openrouter_key_configured;
    let openrouter_endpoint = if openrouter_selected {
        configured_api_url
            .clone()
            .or_else(|| custom_url_from_provider.clone())
            .or_else(|| Some(OPENROUTER_DEFAULT_ENDPOINT.to_string()))
    } else {
        Some(OPENROUTER_DEFAULT_ENDPOINT.to_string())
    };

    let gemini_selected = canonical == "gemini";
    let gemini_key_configured = env_non_empty(&["GEMINI_API_KEY", "GOOGLE_API_KEY"])
        || (gemini_selected && configured_api_key);
    let gemini_configured = gemini_selected || gemini_key_configured;
    let gemini_endpoint = if gemini_selected {
        configured_api_url
            .clone()
            .or_else(|| Some(GEMINI_DEFAULT_ENDPOINT.to_string()))
    } else {
        Some(GEMINI_DEFAULT_ENDPOINT.to_string())
    };

    let compatible_selected = !openrouter_selected
        && (canonical == "compatible"
            || default_provider.starts_with("custom:")
            || default_provider.starts_with("anthropic-custom:")
            || matches!(canonical, "llamacpp" | "llama.cpp" | "vllm" | "lmstudio"));
    let compatible_endpoint = if compatible_selected {
        custom_url_from_provider
            .clone()
            .or_else(|| configured_api_url.clone())
            .or_else(|| Some(COMPATIBLE_DEFAULT_ENDPOINT.to_string()))
    } else {
        Some(COMPATIBLE_DEFAULT_ENDPOINT.to_string())
    };
    let compatible_key_configured = compatible_selected && configured_api_key;
    let compatible_configured = compatible_selected;

    vec![
        InferenceProviderView {
            id: "openai-api",
            name: "OpenAI",
            description: "OpenAI models using an API key",
            status: if openai_configured {
                ProviderStatus::Active
            } else {
                ProviderStatus::Available
            },
            connected: openai_configured,
            setup_capability: None,
            default_endpoint: Some("https://api.openai.com/v1"),
            current_endpoint: if canonical == "openai" {
                configured_api_url
                    .clone()
                    .or_else(|| Some("https://api.openai.com/v1".to_string()))
            } else {
                Some("https://api.openai.com/v1".to_string())
            },
            default_model: Some("gpt-4.1-mini"),
            configured_model: if canonical == "openai" {
                configured_model.clone()
            } else {
                None
            },
            requires_api_key: true,
            api_key_configured: openai_configured,
        },
        InferenceProviderView {
            id: "openai-codex",
            name: "ChatGPT Sign-In (Codex OAuth)",
            description: "ChatGPT subscription models via OAuth device-code login",
            status: if codex_connected {
                ProviderStatus::Active
            } else {
                ProviderStatus::Available
            },
            connected: codex_connected,
            setup_capability: Some("oauth_device_code"),
            default_endpoint: None,
            current_endpoint: None,
            default_model: Some("gpt-5.3-codex"),
            configured_model: if canonical == "openai-codex" {
                configured_model.clone()
            } else {
                None
            },
            requires_api_key: false,
            api_key_configured: codex_connected,
        },
        InferenceProviderView {
            id: "openrouter",
            name: "OpenRouter",
            description: "Multi-model gateway backed by OpenAI-compatible routing at openrouter.ai",
            status: if openrouter_configured {
                ProviderStatus::Active
            } else {
                ProviderStatus::Available
            },
            connected: openrouter_configured,
            setup_capability: Some("provider_config"),
            default_endpoint: Some(OPENROUTER_DEFAULT_ENDPOINT),
            current_endpoint: openrouter_endpoint,
            default_model: Some("openai/gpt-4.1-mini"),
            configured_model: if openrouter_selected {
                configured_model.clone()
            } else {
                None
            },
            requires_api_key: true,
            api_key_configured: openrouter_key_configured,
        },
        InferenceProviderView {
            id: "gemini",
            name: "Google Gemini / Vertex AI",
            description: "Google AI API key or custom Vertex AI OpenAI-compatible endpoint",
            status: if gemini_configured {
                ProviderStatus::Active
            } else {
                ProviderStatus::Available
            },
            connected: gemini_configured,
            setup_capability: Some("provider_config"),
            default_endpoint: Some(GEMINI_DEFAULT_ENDPOINT),
            current_endpoint: gemini_endpoint,
            default_model: Some("gemini-2.5-flash"),
            configured_model: if gemini_selected {
                configured_model.clone()
            } else {
                None
            },
            requires_api_key: true,
            api_key_configured: gemini_key_configured,
        },
        InferenceProviderView {
            id: "compatible",
            name: "Local / Custom Endpoint",
            description: "OpenAI-compatible local or private server (llama.cpp, Ollama, vLLM, LM Studio)",
            status: if compatible_configured {
                ProviderStatus::Active
            } else {
                ProviderStatus::Available
            },
            connected: compatible_configured,
            setup_capability: Some("provider_config"),
            default_endpoint: Some(COMPATIBLE_DEFAULT_ENDPOINT),
            current_endpoint: compatible_endpoint,
            default_model: Some("qwen3-coder"),
            configured_model: if compatible_selected {
                configured_model
            } else {
                None
            },
            requires_api_key: false,
            api_key_configured: compatible_key_configured,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_five_active_providers_and_shelves_anthropic() {
        let config = Config::default();
        let providers = list_inference_providers(&config, false);
        let ids: Vec<&str> = providers.iter().map(|p| p.id).collect();
        assert_eq!(
            ids,
            vec![
                "openai-api",
                "openai-codex",
                "openrouter",
                "gemini",
                "compatible"
            ]
        );
        assert!(!ids.contains(&"anthropic"));
    }

    #[test]
    fn detects_openrouter_gemini_and_compatible_configs() {
        let mut config = Config::default();
        config.default_provider = Some("openrouter".into());
        config.api_url = Some("https://openrouter.ai/api/v1".into());
        config.api_key = Some("sk-or-test".into());
        config.default_model = Some("openai/gpt-4.1-mini".into());

        let providers = list_inference_providers(&config, false);
        let openrouter = providers.iter().find(|p| p.id == "openrouter").unwrap();
        assert!(openrouter.connected);
        assert_eq!(openrouter.status, ProviderStatus::Active);
        assert!(openrouter.api_key_configured);
        assert_eq!(
            openrouter.configured_model.as_deref(),
            Some("openai/gpt-4.1-mini")
        );

        let compatible = providers.iter().find(|p| p.id == "compatible").unwrap();
        assert!(!compatible.connected);

        let mut local_cfg = Config::default();
        local_cfg.default_provider = Some("compatible".into());
        local_cfg.api_url = Some("http://127.0.0.1:8080/v1".into());
        local_cfg.default_model = Some("qwen3-coder".into());
        let local_providers = list_inference_providers(&local_cfg, false);
        let local = local_providers
            .iter()
            .find(|p| p.id == "compatible")
            .unwrap();
        assert!(local.connected);
        assert_eq!(
            local.current_endpoint.as_deref(),
            Some("http://127.0.0.1:8080/v1")
        );
        assert!(!local.requires_api_key);
    }
}
