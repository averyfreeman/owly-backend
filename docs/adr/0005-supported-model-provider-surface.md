# ADR-0005: Supported inference provider surface

**Status:** Accepted (Updated for v0.6.x)  
**Date:** 2026-12-12

## Context

Owly inherited a large catalog of 27 model providers and aliases. Carrying unmaintained provider implementations increases compile times, test bloat, and startup drift. At the same time, operators need first-class configuration for:

- OpenAI (API key or ChatGPT OAuth device-code sign-in),
- OpenRouter (multi-model gateway via OpenAI-compatible API),
- Google Gemini / Vertex AI (Google AI API key or Vertex AI OpenAI-compatible endpoints), and
- Local or self-hosted OpenAI-compatible inference servers (`llama.cpp`, Ollama, vLLM, LM Studio).

## Decision

1. `GET /api/providers` and the Owly UI surface five active **Inference Providers**:
   - `openai-api` (canonical `openai`: OpenAI API key)
   - `openai-codex` (ChatGPT OAuth device-code login, including `codex` alias)
   - `openrouter` (OpenRouter multi-model gateway preset backed by the OpenAI-compatible client at `https://openrouter.ai/api/v1`)
   - `gemini` (Google Gemini / Vertex AI — API key + customizable endpoint URL defaulting to Google AI and supporting Vertex AI OpenAI-compatible endpoints; includes `google`, `google-gemini`, `vertex`, and `vertex-ai` aliases)
   - `compatible` (Local / Custom OpenAI-compatible endpoint such as `llama.cpp`, Ollama, vLLM, or LM Studio — custom endpoint URL + optional API key + model; also accepts `custom:<URL>` syntax)
2. `anthropic` is **shelved** from active `list_inference_providers` catalog listings and UI dropdowns for now. `src/providers/anthropic.rs` remains dormant in the backend codebase so Anthropic can be re-enabled later without rewriting the adapter.
3. Retired provider modules (`bedrock`, `copilot`, `glm`, `ollama` as a separate native provider, `telnyx`) remain removed. Local servers such as `llama.cpp`, Ollama, vLLM, and LM Studio use the `compatible` provider.
4. Startup refuses an unsupported default provider and directs the operator to `owlyd migrate-provider --to openai|openai-codex`.
5. Inference provider endpoints live under `/api/providers/*` (including `PUT /api/providers/{provider_id}/config` and `POST /api/providers/test`) rather than the retired `/api/integrations/*` namespace.

## Consequences

- `owlyd`, `owly-web`, and `owly-desktop` expose a focused, actively tested 5-provider surface with first-class endpoint testing and encrypted-at-rest credential persistence.
- `anthropic` can be restored cleanly later by re-adding its catalog entry without reviving dead adapters.
- Providers remain cleanly separated from Messaging Channels (`/api/channels`), Host Capabilities (`/api/host/capabilities`), Plugins (`/api/plugins/*`), and MCP Servers (`/api/mcp/*`).
