# Owly Domain Glossary

This glossary defines terms used in provider, authentication and skill documentation.

| Term | Meaning |
|---|---|
| **Codex App Server** | The local JSON-RPC service launched by `codex app-server`. Owly uses it through the separate `codex-app-server` provider. |
| **Codex-managed account** | The account and OAuth credentials owned by the Codex CLI under its effective `CODEX_HOME`. Owly invokes account operations but does not read or persist its tokens. |
| **Owly auth profile** | A credential profile stored by Owly for providers such as `openai-codex`. It is independent of the Codex CLI account. |
| **Model catalog** | Model IDs returned by a provider's discovery interface. Listing a model does not guarantee account entitlement or successful inference. |
| **Ephemeral thread** | A Codex App Server thread that is not materialized as durable conversation history. |
| **Native chat stream** | One authenticated chat turn over `/ws/chat/stream`. The gateway forwards provider text and, for eligible local tools, display-safe progress. The final response identifies the saved conversation. |
| **Prompt-guided tool calling** | Owly's text protocol for asking the model to request a Owly tool. The model does not receive direct authority to execute that tool. |
| **Gateway session token** | A bounded-TTL, revocable token issued by `POST /api/auth/login` (and optionally set as an `HttpOnly` `owly_session` cookie) for CLI, web, and mobile clients. Distinct from upstream LLM provider OAuth credentials managed by `owly auth`. |
| **Observability sink** | An optional external HTTP endpoint (`gateway.observability_sink_url`) to which `BroadcastObserver` forwards telemetry events when diverting observability away from client SSE streams. |
| **Zero-vaporware rule** | Engineering contract (`ADR-0003`) prohibiting `ComingSoon` registry placeholders and `bail!`-only dead-end CLI subcommands. |
| **Skill profile** | An operator-selected set of reviewed skill guidance for one conversation. It is independent of a provider auth profile and grants no tool permissions. |
| **Profile revision** | The identity of the reviewed skill scope pinned when a conversation starts. |
| **Inference Provider** | An approved LLM backend and its auth flow (`openai`, `openai-codex`, `anthropic`, `gemini`, `compatible`). Surfaced under `/api/providers/*`. |
| **Messaging Channel** | An external bidirectional chat transport (`telegram`, `discord`, `slack`, `imessage`, `matrix`, `irc`, `email`, `webhook`). Surfaced under `/api/channels`. |
| **Plugin** | A declarative marketplace bundle (`plugin.json` / `marketplace.json`) contributing skills, slash commands, hooks, and optional `.mcp.json` server proposals. Distinct from live MCP server runtimes. |
| **MCP Server** | An external Model Context Protocol process (`stdio`) or remote endpoint (`Streamable HTTP/SSE`) exposing tools and resources under explicit security approval. |
| **Host Capability** | A local execution surface on the daemon host (`shell`, `filesystem`, `browser`, `cron`, `macos-skills`). Surfaced under `/api/host/capabilities`. |
| **Prompt Sigils** | Composer triggers for structured turns: `/` slash commands (start-of-input), `@` context attachments, `+` skills, and `%` plugins. |
