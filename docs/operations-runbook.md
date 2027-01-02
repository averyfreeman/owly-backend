# Owly Operations Runbook

This runbook is for operators who maintain availability, security posture, and incident response.

Last verified: **November 9, 2026**.

## Scope

Use this document for day-2 operations:

- starting and supervising runtime
- health checks and diagnostics
- safe rollout and rollback
- incident triage and recovery

For first-time installation, start from [one-click-bootstrap.md](one-click-bootstrap.md).

## Runtime Modes

| Mode | Command | When to use |
|---|---|---|
| Foreground runtime | `owly daemon` | local debugging, short-lived sessions |
| Foreground gateway only | `owly gateway` | webhook/API endpoint testing and client connectivity |
| User service | `owly service install && owly service start` | persistent operator-managed runtime |

The web and desktop clients are maintained separately from the daemon. The
[desktop guides](https://github.com/averyfreeman/owly-desktop)
cover its daemon lifecycle and local pairing recovery. The backend's private
control-socket contract is documented in
[Desktop control socket security](security/desktop-control-socket.md).

## Baseline Operator Checklist

1. Validate configuration:

```bash
owly status
```

2. Verify diagnostics:

```bash
owly doctor
owly channel doctor
```

3. Start runtime:

```bash
owly daemon
```

4. For persistent user session service:

```bash
owly service install
owly service start
owly service status
```

## Health and State Signals

| Signal | Command / File | Expected |
|---|---|---|
| Config validity | `owly doctor` | no critical errors |
| Channel connectivity | `owly channel doctor` | configured channels healthy |
| Runtime summary | `owly status` | expected provider/model/channels |
| Daemon heartbeat/state | `~/.owly/daemon_state.json` | file updates periodically |

## Logs and Diagnostics

### macOS arm64 (service wrapper logs)

- `~/.owly/logs/daemon.stdout.log`
- `~/.owly/logs/daemon.stderr.log`

### Linux (systemd user service)

```bash
journalctl --user -u owly.service -f
```

## Model Catalog Updates

The local `model-catalog.toml` is a complete replacement for the bundled catalog. Keep a copy of the last known-good file before editing it. Catalog lookup is offline; provider discovery uses the separate `owly models refresh` command and cache.

For a running gateway, send `POST /api/models/catalog/reload` with a valid stored paired bearer token. A `200` response publishes the validated catalog for later lookups. A `400` response means parsing or validation failed; the gateway keeps the last valid snapshot. Run `owly models list` locally to see the loading error, repair the file, and retry. Daemon logs record rejection without file contents. Restarting with an invalid existing file also fails explicitly, so restore a valid file before restarting.

The cutoff for curated menus, recommendations, and built-in prices advances with the date. Existing configured model IDs stay selected after they age out. Before changing the bundled catalog, verify exact IDs, release dates, aliases, rate conditions, and direct sources; omit a price when one flat input/output pair would be misleading. See [catalog schema and sources](config-reference.md#curated-model-catalog).

## Incident Triage Flow (Fast Path)

1. Snapshot system state:

```bash
owly status
owly doctor
owly channel doctor
```

2. Check service state:

```bash
owly service status
```

3. If service is unhealthy, restart cleanly:

```bash
owly service stop
owly service start
```

4. If channels still fail, verify allowlists and credentials in `~/.owly/config.toml`.

5. If gateway is involved, verify bind/auth settings (`[gateway]`) and local reachability.

## Safe Change Procedure

Before applying config changes:

1. backup `~/.owly/config.toml`
2. apply one logical change at a time
3. run `owly doctor`
4. restart daemon/service
5. verify with `status` + `channel doctor`

## Rollback Procedure

If a rollout regresses behavior:

1. restore previous `config.toml`
2. restart runtime (`daemon` or `service`)
3. confirm recovery via `doctor` and channel health checks
4. document incident root cause and mitigation

## Related Docs

- [one-click-bootstrap.md](one-click-bootstrap.md)
- [troubleshooting.md](troubleshooting.md)
- [config-reference.md](config-reference.md)
- [commands-reference.md](commands-reference.md)
