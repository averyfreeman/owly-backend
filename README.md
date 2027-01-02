<p align="center">
  <img src="assets/mascot.png" alt="Owly mascot, a wise owl wearing glasses and a graduation cap" width="200"/>
</p>

# Owly

Owly is a local-first agent runtime written in Rust. It runs tasks on your computer, connects to model providers, and keeps its state on your machine.

> [!WARNING]
> Owly is an early preview. Interfaces and configuration formats can change between releases.

## What it does

- Chats with you in the terminal.
- Stays in the background and answers messages from channels such as Telegram, Discord, Slack, Matrix, WhatsApp, iMessage, email, IRC and Nostr.
- Serves an HTTP, SSE and websocket gateway for the web, desktop and mobile clients.
- Calls OpenAI-compatible and other model providers.
- Runs tools under an explicit security policy.
- Keeps memory between sessions in SQLite, Markdown, Lucid or PostgreSQL, or turns memory off.

## Subsystems

The code is organized around traits. Each trait has swappable implementations.

| Trait | Purpose |
|---|---|
| `Provider` | Model backends |
| `Channel` | Messaging platforms |
| `Tool` | Execution surfaces |
| `Memory` | Persistence and recall |
| `Observer` | Observability |
| `RuntimeAdapter` | Runtime isolation |

## Supported hosts

| Host | Rust target |
|---|---|
| `linux-amd64` | `x86_64-unknown-linux-gnu` |
| `linux-arm64` | `aarch64-unknown-linux-gnu` |
| `aarch64-darwin` | `aarch64-apple-darwin` |

Other platforms are not supported. This includes Windows, Intel macOS, Android and embedded targets.

## Repositories

| Repository | Content |
|---|---|
| [`owly-backend`](https://github.com/averyfreeman/owly-backend) | This repository: daemon, CLI and gateway |
| [`owly-web`](https://github.com/averyfreeman/owly-web) | Vue web client |
| [`owly-desktop`](https://github.com/averyfreeman/owly-desktop) | Tauri desktop client |
| [`owly-mobile`](https://github.com/averyfreeman/owly-mobile) | Mobile client contracts and notes |

## Quick start

You need a Rust toolchain, the standard build tools for your platform, and either a provider API key or a local model endpoint.

Install Rust with [rustup](https://rustup.rs). On macOS, run `xcode-select --install`. On Debian or Ubuntu, run `sudo apt install build-essential pkg-config`.

Clone the repository and run onboarding:

```bash
git clone https://github.com/averyfreeman/owly-backend.git
cd owly-backend
cargo run -- onboard --interactive
```

Start a chat session:

```bash
cargo run -- agent
```

Run a single prompt:

```bash
cargo run -- agent -m "Summarize today's logs"
```

### Docker

Copy the example environment file and add a provider API key:

```bash
cp .env.example .env
docker compose up -d --build
```

The gateway listens on `http://127.0.0.1:42617` (loopback only). On first start, it prints a one-time pairing code. Read it with `docker compose logs owly` and enter it in a client. See [`docs/docker-deployment.md`](docs/docker-deployment.md).

## Run modes

| Command | Use |
|---|---|
| `owly agent` | Direct chat in the terminal |
| `owly daemon` | Channels, gateway, heartbeat and scheduler in the foreground |
| `owly gateway` | Only the gateway |
| `owly channel start` | Only the configured channels |
| `owly service install` | Register the daemon as an OS service |

After you install the service, use `owly service start`, `owly service restart` and `owly service status` to manage it.

## Configuration

Owly reads `~/.owly/config.toml`. The default workspace is `~/.owly/workspace`. Many settings can also be set with `OWLY_*` environment variables.

```toml
api_key = "sk-..."
default_provider = "openai"
default_model = "MODEL_ID"
default_temperature = 0.7

[memory]
backend = "sqlite"
auto_save = true
embedding_provider = "none"
```

Some providers ignore `default_temperature`. See [`docs/config-reference.md`](docs/config-reference.md) for all settings, and [`docs/providers-reference.md`](docs/providers-reference.md) and [`docs/channels-reference.md`](docs/channels-reference.md) for providers and channels.

## Authentication

Owly stores credentials per provider and per profile. Use `owly auth login`, `owly auth paste-token`, `owly auth refresh`, `owly auth use`, `owly auth list`, `owly auth status` and `owly auth logout`. Run `owly auth --help` for the options of each command.

## Security

Owly fails closed where practical. The defaults are:

- The gateway binds to localhost.
- Gateway clients must pair before they can connect.
- File access is limited to the workspace.
- Channels deny all senders until you add an allowlist.
- Secrets can be stored encrypted.
- A security policy controls which tools and commands can run.

Do not expose the gateway without reviewing the bind and tunnel settings. Review tool and command permissions before you enable broad autonomy. See [`docs/security/README.md`](docs/security/README.md).

## macOS app skills

On macOS, Owly can load reviewed skill packages for apps such as Calendar, Notes, Reminders, Numbers, Pages and Keynote. The packages are in [`contrib/skills-macos`](contrib/skills-macos). The daemon must run in a logged-in user session, and macOS must grant it Automation permission. See [`docs/adr/0007-shared-macos-profile-skills.md`](docs/adr/0007-shared-macos-profile-skills.md).

## Development

Run these checks before you commit:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

`./dev/ci.sh all` runs the full local validation. GitHub Actions workflows are disabled for now. To turn them on again, run `scripts/toggle-automation.sh enable`.

## Documentation

- [`docs/README.md`](docs/README.md): documentation hub
- [`docs/SUMMARY.md`](docs/SUMMARY.md): table of contents
- [`docs/commands-reference.md`](docs/commands-reference.md): CLI reference
- [`docs/operations-runbook.md`](docs/operations-runbook.md): operations
- [`docs/troubleshooting.md`](docs/troubleshooting.md): troubleshooting
- [`AGENTS.md`](AGENTS.md): engineering rules for contributors

## License

[MIT](LICENSE)
</Content>
