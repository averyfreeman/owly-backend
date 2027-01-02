---
title: Deployment & Docker
description: Run the Owly daemon locally, via Docker Compose, or behind a TLS reverse proxy.
---

## Docker Quick Start

```bash
cp .env.example .env
docker compose up -d --build
docker compose logs owly
```

The gateway listens on `http://127.0.0.1:42617` (loopback only) by default and prints a one-time 6-digit pairing code on first startup.

## Shared Multi-User Deployments

Use `owlyd daemon --shared` behind a TLS reverse proxy (such as Tailscale Serve or Nginx) to serve remote `owly-web`, `owly-cli`, and `owly-mobile` clients over HTTPS/WSS.

- Mint invitations with `owlyd invite --employee-id <id>`.
- Revoke sessions with `owlyd revoke-employee <id>`.
- Authorize host-owned provider changes with single-use `owlyd owner-code`.
