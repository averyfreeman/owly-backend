//! Headless daemon entrypoint (`owlyd`) for Owly.
//!
//! `owlyd` hosts the Axum HTTP/WebSocket gateway, configured messaging channels, cron scheduler,
//! heartbeat supervisor, OS service management, and host-owner administration commands
//! (`invite`, `revoke-employee`, `owner-code`, `migrate-provider`, `desktop-info`, `openapi`).

use anyhow::Result;
use clap::{Parser, Subcommand, ValueEnum};
use owly::{
    ChannelCommands, Config, CronCommands, ServiceCommands,
    config::provider_migration::{MigrationPlan, ProviderChoice},
    daemon::control::ControlRequest,
    environment,
};
use tracing_subscriber::{EnvFilter, fmt};

#[derive(Parser, Debug)]
#[command(name = "owlyd")]
#[command(version)]
#[command(about = "Owly headless daemon (gateway, channels, cron, and OS service manager).")]
struct DaemonCli {
    #[arg(long, global = true)]
    config_dir: Option<String>,

    #[arg(short = 'v', long, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: DaemonCommands,
}

#[derive(Subcommand, Debug)]
enum DaemonCommands {
    /// Start the HTTP/WebSocket gateway server
    Gateway {
        #[arg(long)]
        host: Option<String>,
        #[arg(short, long)]
        port: Option<u16>,
    },
    /// Start the full autonomous runtime (gateway + channels + heartbeat + scheduler)
    Daemon {
        #[arg(long)]
        host: Option<String>,
        #[arg(short, long)]
        port: Option<u16>,
        /// Allow the desktop host to manage this daemon's lifecycle.
        #[arg(long, conflicts_with = "shared")]
        desktop_managed: bool,
        /// Start the shared employee enrollment API behind a TLS reverse proxy.
        #[arg(long)]
        shared: bool,
    },
    /// Issue a host-approved invitation for a new employee or another device.
    Invite {
        #[arg(long)]
        employee_id: Option<String>,
    },
    /// Revoke an employee and all their device sessions.
    RevokeEmployee { employee_id: String },
    /// Issue a short-lived owner code for provider settings in a shared daemon.
    OwnerCode,
    /// Preview and explicitly migrate an unsupported default model provider.
    MigrateProvider {
        /// Supported target: openai or openai-codex.
        #[arg(long, value_enum)]
        to: MigrationTarget,
        /// Confirm the displayed migration plan without an interactive prompt.
        #[arg(long, short = 'y')]
        yes: bool,
    },
    /// Manage channels (Telegram, Discord, Slack, etc.)
    Channel {
        #[command(subcommand)]
        channel_command: ChannelCommands,
    },
    /// Configure and manage scheduled tasks
    Cron {
        #[command(subcommand)]
        cron_command: CronCommands,
    },
    /// Manage OS background service (systemd / OpenRC / launchd)
    Service {
        #[arg(long, default_value = "auto")]
        service_init: String,
        #[command(subcommand)]
        service_command: ServiceCommands,
    },
    /// Run diagnostics on daemon config and runtime
    Doctor,
    /// Print desktop sidecar connection settings JSON
    DesktopInfo,
    /// Print Gateway OpenAPI 3.1.0 specification JSON
    Openapi,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum MigrationTarget {
    Openai,
    OpenaiCodex,
}

impl From<MigrationTarget> for ProviderChoice {
    fn from(target: MigrationTarget) -> Self {
        match target {
            MigrationTarget::Openai => Self::OpenAi,
            MigrationTarget::OpenaiCodex => Self::ChatGpt,
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = DaemonCli::parse();

    let default_level = if cli.verbose
        || matches!(
            cli.command,
            DaemonCommands::Gateway { .. }
                | DaemonCommands::Daemon { .. }
                | DaemonCommands::Channel { .. }
                | DaemonCommands::Service { .. }
        ) {
        "info"
    } else {
        "error"
    };

    let subscriber = fmt::Subscriber::builder()
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_level)),
        )
        .finish();
    let _ = tracing::subscriber::set_global_default(subscriber);

    if let Some(dir) = &cli.config_dir {
        let dir = dir.trim();
        anyhow::ensure!(!dir.is_empty(), "--config-dir cannot be empty");
        environment::set_config_dir_override(Some(std::ffi::OsStr::new(dir)));
    }

    if matches!(cli.command, DaemonCommands::Openapi) {
        println!(
            "{}",
            serde_json::to_string_pretty(&owly::gateway::openapi::openapi_document())?
        );
        return Ok(());
    }

    if let DaemonCommands::MigrateProvider { to, yes } = &cli.command {
        return migrate_provider(*to, *yes).await;
    }

    let config = Config::load_or_init().await?;

    if matches!(
        &cli.command,
        DaemonCommands::Gateway { .. } | DaemonCommands::Daemon { .. }
    ) {
        validate_startup_provider(&config)?;
    }

    match cli.command {
        DaemonCommands::Gateway { host, port } => {
            let host = host.unwrap_or_else(|| config.gateway.host.clone());
            let port = port.unwrap_or(config.gateway.port);
            owly::gateway::run_gateway(&host, port, config).await
        }
        DaemonCommands::Daemon {
            host,
            port,
            desktop_managed,
            shared,
        } => {
            let host = host.unwrap_or_else(|| config.gateway.host.clone());
            let port = port.unwrap_or(config.gateway.port);
            if shared {
                owly::daemon::shared::run(config, host, port).await
            } else {
                owly::daemon::run(config, host, port, desktop_managed).await
            }
        }
        DaemonCommands::Invite { employee_id } => {
            employee_control(&config, ControlRequest::CreateInvitation { employee_id }).await
        }
        DaemonCommands::RevokeEmployee { employee_id } => {
            employee_control(&config, ControlRequest::RevokeEmployee { employee_id }).await
        }
        DaemonCommands::OwnerCode => owner_code(&config).await,
        DaemonCommands::MigrateProvider { .. } => unreachable!("handled before config loading"),
        DaemonCommands::Channel { channel_command } => {
            owly::channels::handle_command(channel_command, &config).await
        }
        DaemonCommands::Cron { cron_command } => owly::cron::handle_command(cron_command, &config),
        DaemonCommands::Service {
            service_init,
            service_command,
        } => {
            let init_sys = service_init.parse()?;
            owly::service::handle_command(&service_command, &config, init_sys)
        }
        DaemonCommands::Doctor => owly::doctor::run(&config),
        DaemonCommands::DesktopInfo => {
            let payload = serde_json::json!({
                "gateway_host": config.gateway.host,
                "gateway_port": config.gateway.port,
            });
            println!("{}", serde_json::to_string(&payload)?);
            Ok(())
        }
        DaemonCommands::Openapi => unreachable!(),
    }
}

fn validate_startup_provider(config: &Config) -> Result<()> {
    let provider = config.default_provider.as_deref().unwrap_or("openai");
    anyhow::ensure!(
        owly::config::provider_migration::is_supported_provider(provider),
        "The configured default provider is outside this release's supported choices. The original config was not changed. Run `owlyd migrate-provider --to openai` or `owlyd migrate-provider --to openai-codex` to review a backed-up migration."
    );
    Ok(())
}

async fn migrate_provider(target: MigrationTarget, yes: bool) -> Result<()> {
    use std::io::{self, Write};

    let path = Config::resolve_runtime_config_path().await?;
    let plan = MigrationPlan::preview(path, target.into()).await?;
    println!("Config: {}", plan.path.display());
    println!(
        "Provider: {:?} → {}",
        plan.from_provider,
        plan.target.provider_id()
    );
    println!("Planned changes:");
    for change in &plan.changes {
        println!("  - {change}");
    }
    println!("Other settings are preserved. No credential values are shown.");

    if plan.changes.len() == 1 && plan.changes[0].starts_with("No changes") {
        return Ok(());
    }

    if !yes {
        print!("Apply this migration and create a recoverable backup? [y/N] ");
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if !matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            println!("Cancelled. The config was not changed.");
            return Ok(());
        }
    }

    let backup = plan.apply().await?;
    println!(
        "Migration applied. Original config backup: {}",
        backup.display()
    );
    Ok(())
}

async fn employee_control(config: &Config, request: ControlRequest) -> Result<()> {
    use anyhow::Context as _;
    let directory = config
        .config_path
        .parent()
        .context("missing shared gateway config directory")?;
    let response = owly::daemon::control::request_shared(directory, request).await?;
    if !response.ok {
        anyhow::bail!(
            "{}",
            response
                .error
                .as_deref()
                .unwrap_or("employee control request failed")
        );
    }
    println!("{}", serde_json::to_string(&response)?);
    Ok(())
}

async fn owner_code(config: &Config) -> Result<()> {
    use anyhow::Context as _;
    let directory = config
        .config_path
        .parent()
        .context("missing shared gateway config directory")?;
    let response =
        owly::daemon::control::request_shared(directory, ControlRequest::IssueOwnerCode).await?;
    if !response.ok {
        anyhow::bail!(
            "{}",
            response
                .error
                .unwrap_or_else(|| "failed to issue owner code".to_owned())
        );
    }
    let code = response
        .code
        .context("daemon did not return an owner code")?;
    let expires_at = response.expires_at.unwrap_or_else(|| "soon".to_owned());
    println!(
        "Owner code: {code}\nExpires at: {expires_at}\nPaste this code into the Owly OpenAI settings screen."
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_launcher_can_start_the_daemon_with_its_existing_arguments() {
        let cli = DaemonCli::try_parse_from(["owlyd", "daemon", "--desktop-managed"])
            .expect("the packaged desktop launcher uses --desktop-managed");
        assert!(matches!(
            cli.command,
            DaemonCommands::Daemon {
                host: None,
                port: None,
                desktop_managed: true,
                shared: false
            },
        ));
    }

    #[test]
    fn host_owner_code_command_is_available_for_shared_settings() {
        let cli = DaemonCli::try_parse_from(["owlyd", "owner-code"]).unwrap();
        assert!(matches!(cli.command, DaemonCommands::OwnerCode));
    }

    #[test]
    fn provider_migration_command_requires_a_supported_target() {
        let cli = DaemonCli::try_parse_from(["owlyd", "migrate-provider", "--to", "openai-codex"])
            .unwrap();
        assert!(matches!(
            cli.command,
            DaemonCommands::MigrateProvider {
                to: MigrationTarget::OpenaiCodex,
                yes: false
            }
        ));
        assert!(
            DaemonCli::try_parse_from(["owlyd", "migrate-provider", "--to", "anthropic"]).is_err()
        );
    }

    #[test]
    fn daemon_startup_rejects_unsupported_default_provider() {
        let mut config = Config::default();
        config.default_provider = Some("bedrock".to_owned());
        let error = validate_startup_provider(&config).unwrap_err();
        assert!(error.to_string().contains("migrate-provider"));

        for supported in [
            "openai",
            "openai-codex",
            "openrouter",
            "anthropic",
            "gemini",
            "compatible",
        ] {
            config.default_provider = Some(supported.to_owned());
            assert!(validate_startup_provider(&config).is_ok());
        }
    }
}
