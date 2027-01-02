---
title: Extension Traits
description: How to extend Owly providers, channels, tools, memory, observers, and runtimes.
---

Every major subsystem in `owly-backend` is defined by a narrow Rust trait under `src/*/traits.rs` and wired via factory registration in its sibling `mod.rs`:

- `src/providers/traits.rs` (`Provider`) — LLM chat completion & streaming backends.
- `src/channels/traits.rs` (`Channel`) — Telegram, Discord, Slack, Matrix, WhatsApp, email, IRC, and Nostr transports.
- `src/tools/traits.rs` (`Tool`) — sandboxed tools with JSON schema declarations and verification reports.
- `src/memory/traits.rs` (`Memory`) — SQLite, Markdown, Lucid, PostgreSQL, or noop persistence.
- `src/observability/traits.rs` (`Observer`) — structured lifecycle events and cost telemetry.
- `src/runtime/traits.rs` (`RuntimeAdapter`) — native, Docker, and Wasm execution environments.
- `src/security/traits.rs` (`Sandbox`) — OS-level process isolation wrappers.

See the auto-generated [Rust Crates & Traits Reference](/owly-backend/reference/crates-and-traits/) for the complete live symbol inventory.
