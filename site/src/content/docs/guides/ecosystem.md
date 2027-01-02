---
title: Owly Ecosystem
description: Documentation and source links across the 4-repository Owly ecosystem.
---

Owly splits runtime, browser UI, native desktop host, and native mobile clients into four dedicated repositories synchronized by `owly-backend`'s OpenAPI 3.1 contract.

| Repository | Role | Documentation | Source |
| :--- | :--- | :--- | :--- |
| **`owly-backend`** | Headless Rust runtime, gateway, daemon, and CLI | [averyfreeman.github.io/owly-backend](https://averyfreeman.github.io/owly-backend/) | [GitHub](https://github.com/averyfreeman/owly-backend) |
| **`owly-web`** | Standalone Vue 3 + TypeScript browser SPA | [averyfreeman.github.io/owly-web](https://averyfreeman.github.io/owly-web/) | [GitHub](https://github.com/averyfreeman/owly-web) |
| **`owly-desktop`** | Tauri 2 desktop app bundling `owly-web` + `owly` sidecar | [averyfreeman.github.io/owly-desktop](https://averyfreeman.github.io/owly-desktop/) | [GitHub](https://github.com/averyfreeman/owly-desktop) |
| **`owly-mobile`** | Native Android (Kotlin/Compose) & iOS (Swift/SwiftUI) clients | [averyfreeman.github.io/owly-mobile](https://averyfreeman.github.io/owly-mobile/) | [GitHub](https://github.com/averyfreeman/owly-mobile) |
