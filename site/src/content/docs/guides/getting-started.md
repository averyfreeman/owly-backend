---
title: Getting Started
description: Install prerequisites, onboard Owly, and start chatting or running the daemon.
---

## Supported Hosts

| Host | Rust Target |
| :--- | :--- |
| `linux-amd64` | `x86_64-unknown-linux-gnu` |
| `linux-arm64` | `aarch64-unknown-linux-gnu` |
| `aarch64-darwin` | `aarch64-apple-darwin` |

## Build & Onboard

Install Rust via [rustup](https://rustup.rs) along with platform build tools (`xcode-select --install` on macOS, or `build-essential pkg-config` on Debian/Ubuntu).

```bash
git clone https://github.com/averyfreeman/owly-backend.git
cd owly-backend
cargo run -- onboard --interactive
```

## Common Run Modes

- `owly agent` — interactive terminal chat session.
- `owly agent -m "Summarize today's logs"` — single non-interactive prompt.
- `owly daemon` — gateway, messaging channels, heartbeat, and scheduler in the foreground.
- `owly gateway` — headless HTTP/WebSocket/SSE API gateway only (`http://127.0.0.1:42617`).
- `owly service install` — register the daemon as an OS user service (`launchd` / `systemd`).

## Auth Separation

- `owly auth` manages **upstream LLM provider credentials** (OAuth or API keys).
- `owly login` / `owly ask` / `owly logout` (and `owly-cli`) manage **remote Owly gateway sessions** stored with mode `0600`.
