# Architecture Blueprint (`owly-backend`)

`owly-backend` is a local-first, headless Rust agent runtime, HTTP/WebSocket/SSE gateway, multi-channel daemon, and remote CLI workspace targeting `linux-amd64`, `linux-arm64`, and `aarch64-darwin`. It exposes a machine-readable OpenAPI 3.1 contract (`GET /api/openapi.json` and `docs/openapi.json`) consumed by `owly-web`, `owly-desktop`, and `owly-mobile`.

## Core Components

| Component | Path | Responsibility | Public Interface | Data Owned | Entry Points |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Core Library | `src/lib.rs`, `src/main.rs` | Unified `owly` CLI, agent loop, config, gateway, channels, tools, memory, security, and service lifecycle | `owly::*` modules and `owly` CLI subcommands | `~/.owly/config.toml`, `~/.owly/workspace/`, `~/.owly/session.json` | `src/main.rs` (`owly`) |
| Headless Daemon Binary | `crates/owlyd/src/main.rs` | Dedicated headless daemon (`owlyd`) running gateway, channels, heartbeat, scheduler, and owner-code minting | `owlyd` CLI flags/subcommands | Runtime daemon state, Unix control socket | `crates/owlyd/src/main.rs` |
| Remote CLI Client | `crates/owly-cli/src/main.rs` | Thin HTTP/WebSocket remote controller (`owly-cli`) for pairing, chat, status, and logout | `owly-cli login`, `ask`, `status`, `logout` | `~/.owly/session.json` (`0600`) | `crates/owly-cli/src/main.rs` |
| Shared Protocol Crate | `crates/owly-protocol/src/lib.rs` | Shared HTTP/WebSocket DTOs, session file helpers, and protocol types between `owlyd` and `owly-cli` | `owly_protocol::*` structs & helpers | Serialized JSON/TOML client config DTOs | `crates/owly-protocol/src/lib.rs` |
| Gateway & OpenAPI | `src/gateway/mod.rs`, `src/gateway/openapi.rs` | Axum HTTP/WebSocket (`/ws/chat`), opt-in SSE (`/api/events`), pairing/owner auth, and canonical OpenAPI 3.1 spec | `run_gateway()`, `openapi_document()`, REST/WS routes | Pairing tokens, volatile host-owner tokens | `owly gateway`, `owly daemon`, `owly openapi` |
| Extensible Subsystems | `src/{providers,channels,tools,memory,observability,runtime,security,hooks,grounding,perception}/traits.rs` | Trait-driven adapters for LLM providers, chat transports, sandboxed tools, persistence, telemetry, and sandboxing | `Provider`, `Channel`, `Tool`, `Memory`, `Observer`, `RuntimeAdapter`, `SecurityPolicy`, `Hook`, `Grounding`, `Perception` | SQLite/Markdown/Lucid/Postgres memory, encrypted secrets (`enc2:`) | Factory modules (`*/mod.rs`) |

## Dependency Direction & Test Seams

- `owly-protocol` has zero dependency on `owly`; both `owly-cli` and `owlyd` consume `owly-protocol` cleanly.
- `owlyd` depends on the root `owly` library crate; `owly-cli` remains a thin HTTP/WS client with no dependency on the full runtime crate.
- Core subsystems depend inward on `src/*/traits.rs` and `src/config/`, enabling unit tests (`cargo test --lib --quiet`) to mock providers, channels, tools, and memory without network access.
- Gateway/CLI remote regressions are verified via `tests/` integration suites and `./scripts/api-smoke.sh`.

## Documentation Priority (Top 5 Public Surfaces)

1. `crates/owly-protocol/src/lib.rs` — shared protocol DTOs and session persistence contracts.
2. `src/lib.rs` + all 10 `src/*/traits.rs` — core extension traits (`Provider`, `Channel`, `Tool`, `Memory`, `Observer`, `RuntimeAdapter`, `SecurityPolicy`, `Hook`, `Grounding`, `Perception`).
3. `src/gateway/mod.rs` and `src/gateway/openapi.rs` — Axum gateway lifecycle, auth separation, and OpenAPI 3.1 generator.
4. `crates/owlyd/src/main.rs` and `crates/owly-cli/src/main.rs` — headless daemon and remote CLI entrypoints (mirrored in `man/man1/*.1` and unified Command Reference demos).
5. `src/main.rs` — primary `owly` CLI entrypoint (`onboard`, `agent`, `daemon`, `gateway`, `channel`, `service`, `auth`, `openapi`).

## Pre-Docstring Technical Debt Inventory

- **Stale repository links:** 8 docs files under `docs/` still link to GitHub search queries for `owly-fork-ui` and `owly-fork-desktop-ui` instead of `https://github.com/averyfreeman/owly-web` and `https://github.com/averyfreeman/owly-desktop`.
- **Obsolete i18n stub:** `docs/i18n/README.md` references deleted localized desktop doc trees and conflicts with the English-only documentation policy in `AGENTS.md`.
- **Lint/dead-code hygiene:** Inspect `#[allow(dead_code)]` / `#[allow(unused_imports)]` in `src/tools/mod.rs`, `src/memory/{sqlite,response_cache}.rs`, `src/config/mod.rs`, and `src/security/mod.rs` and prune genuinely unused code before docstring passes.
- **Dependency lockfile maintenance:** Run SemVer-compatible `cargo update` within existing `Cargo.toml` constraints.

## Exclusions

Excluded from docstring writes and generated references: `.git/`, `target/`, `.specify/`, `.agents/`, `.worktrees/`, `.task-runner/`, `.tokensave/`, `site/dist/`, `site/.astro/`, `site/node_modules/`, and `tests/fixtures/`.

> **Handoff note:** `spit-roast:add-docstrings` and `scripts/gen_docs_reference.py` read this blueprint to prioritize public surfaces and architecture docs.
