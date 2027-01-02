//! Thin remote CLI client (`owly-cli`) for `owlyd` over HTTP/WebSocket, with same-user Unix
//! control-socket access for host-owned provider setup.
//!
//! Connection settings are resolved in precedence order from `--url`/`--token` flags,
//! `OWLY_URL`/`OWLY_TOKEN` environment variables, and `~/.owly/client.toml`.

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use dialoguer::Password;
use futures_util::{SinkExt, StreamExt};
use owly_protocol::{
    ChatRequest, ChatResponse, ClientConfig, CronAddRequest, DEFAULT_GATEWAY_URL, LoginRequest,
    LoginResponse, MemoryStoreRequest, PairResponse, WsClientFrame, WsServerFrame,
};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};

#[derive(Parser, Debug)]
#[command(name = "owly")]
#[command(version)]
#[command(
    about = "Remote CLI client for owlyd; host-owned provider settings require the local daemon."
)]
struct Cli {
    /// Base URL of the running owlyd gateway (overrides ~/.owly/client.toml & OWLY_URL)
    #[arg(long, env = "OWLY_URL", global = true)]
    url: Option<String>,

    /// Bearer token for authenticating with owlyd (overrides ~/.owly/client.toml & OWLY_TOKEN)
    #[arg(long, env = "OWLY_TOKEN", global = true)]
    token: Option<String>,

    /// Client connection profile (defaults to ~/.owly/client.toml).
    #[arg(long, global = true)]
    client_config: Option<PathBuf>,

    /// Local owlyd config directory used only to request a host-owner code.
    #[arg(long, env = "OWLY_DAEMON_CONFIG_DIR", global = true)]
    daemon_config_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Pair with a running owlyd instance and save the session token to ~/.owly/client.toml
    Pair {
        /// 6-digit pairing code shown by owlyd
        #[arg(short, long)]
        code: String,
        /// Client identifier saved on the session
        #[arg(long, default_value = "owly-cli")]
        client: String,
        /// Optional token TTL in seconds (uses /api/auth/login when set)
        #[arg(long)]
        ttl_secs: Option<u64>,
    },
    /// Exchange a pairing code for a bounded gateway session.
    Login {
        #[arg(short, long, env = "OWLY_PAIRING_CODE", hide_env_values = true)]
        code: String,
        #[arg(long, default_value = "cli")]
        client: String,
        #[arg(long)]
        ttl_secs: Option<u64>,
    },
    /// Revoke the current gateway session and clear the saved client token.
    Logout,
    /// Show remote daemon health and status
    Status,
    /// Manage host-owned OpenAI provider setup through the shared API.
    Auth {
        #[command(subcommand)]
        action: AuthAction,
    },
    /// Chat with the remote daemon over its HTTP API
    Agent {
        /// Single message to send (omit for interactive REPL)
        #[arg(short, long)]
        message: Option<String>,
        /// Resume an existing conversation.
        #[arg(long)]
        thread_id: Option<String>,
        /// Use the legacy local gateway's WebSocket stream instead.
        #[arg(long, conflicts_with = "thread_id")]
        stream: bool,
    },
    /// View remote conversation history
    History,
    /// View a specific session thread
    Session { thread_id: String },
    /// Show remote cost summary
    Cost,
    /// Inspect the daemon’s reviewed skill profiles.
    Profile {
        #[command(subcommand)]
        action: ProfileAction,
    },
    /// Manage remote memory entries
    Memory {
        #[command(subcommand)]
        action: MemoryAction,
    },
    /// Manage remote cron jobs
    Cron {
        #[command(subcommand)]
        action: CronAction,
    },
    /// Inspect or replace the daemon's configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
}

#[derive(Subcommand, Debug)]
enum ProfileAction {
    /// List skill profiles.
    List,
    /// Preview the staged scope of a skill profile.
    Show { profile_id: String },
    /// Start a new conversation pinned to a reviewed skill profile.
    Start { profile_id: String },
}

#[derive(Subcommand, Debug)]
enum AuthAction {
    /// Start and complete browser-based ChatGPT sign-in.
    Login {
        /// Provider name. Supported: openai-codex, codex.
        provider: String,
    },
    /// List ChatGPT models and current provider selection.
    Models {
        /// Provider name. Supported: openai-codex, codex.
        provider: String,
    },
    /// Apply a model selection to the daemon.
    UseModel {
        /// Provider name. Supported: openai-codex, codex.
        provider: String,
        /// Model ID returned by `owly auth models openai-codex`.
        model: String,
        /// Required when switching the daemon's default provider to Codex.
        #[arg(long)]
        use_as_default: bool,
    },
    /// Inspect, set, or remove the OpenAI API key stored by the daemon.
    Key {
        #[command(subcommand)]
        action: ApiKeyAction,
    },
}

#[derive(Subcommand, Debug)]
enum ApiKeyAction {
    /// Report whether the key comes from daemon configuration or its environment.
    Status,
    /// Check whether OpenAI accepts the configured API key without making an inference request.
    Verify,
    /// Prompt without echo, or explicitly import OPENAI_API_KEY from this process.
    Set {
        #[arg(long)]
        from_env: bool,
    },
    /// Remove the key stored in daemon configuration.
    Clear,
}

#[derive(Subcommand, Debug)]
enum MemoryAction {
    List {
        #[arg(long)]
        query: Option<String>,
        #[arg(long)]
        category: Option<String>,
    },
    Set {
        key: String,
        content: String,
        #[arg(long)]
        category: Option<String>,
    },
    Delete {
        key: String,
    },
}

#[derive(Subcommand, Debug)]
enum CronAction {
    List,
    Add {
        schedule: String,
        command: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        tz: Option<String>,
    },
    Delete {
        id: String,
    },
}

#[derive(Subcommand, Debug)]
enum ConfigAction {
    Get,
    /// Read the Memory backend settings and current revision.
    Memory,
    /// Update the stored Memory backend using the revision from config memory.
    SetMemory {
        #[arg(long)]
        backend: String,
        #[arg(long)]
        revision: String,
    },
    /// Replace configuration with TOML from a file, or from stdin when FILE is '-'.
    Set {
        #[arg(long, value_name = "FILE")]
        file: PathBuf,
    },
}

fn resolve_connection(cli: &Cli, config: &ClientConfig) -> (String, Option<String>) {
    let configured_url = config.base_url.trim_end_matches('/');
    let configured_url = if configured_url.is_empty() {
        DEFAULT_GATEWAY_URL
    } else {
        configured_url
    };
    let base_url = cli
        .url
        .as_deref()
        .unwrap_or(configured_url)
        .trim_end_matches('/');
    let base_url = if base_url.is_empty() {
        DEFAULT_GATEWAY_URL
    } else {
        base_url
    };
    let token = cli.token.clone().or_else(|| {
        if base_url == configured_url {
            config.token.clone()
        } else {
            None
        }
    });
    (base_url.to_owned(), token)
}

async fn login_with_code(
    http: &reqwest::Client,
    base_url: &str,
    code: &str,
    client: &str,
    ttl_secs: Option<u64>,
) -> Result<LoginResponse> {
    http.post(format!("{base_url}/api/auth/login"))
        .timeout(Duration::from_secs(15))
        .header("X-Pairing-Code", code.trim())
        .json(&LoginRequest {
            client: Some(client.to_owned()),
            ttl_secs,
        })
        .send()
        .await
        .context("could not reach the gateway for login")?
        .error_for_status()
        .context("gateway login failed")?
        .json()
        .await
        .context("invalid gateway login response")
}

#[cfg(unix)]
async fn issue_owner_code(config_dir: &Path) -> Result<String> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
    use tokio::net::UnixStream;

    // SAFETY: geteuid has no preconditions and only reads the caller's UID.
    let uid = unsafe { libc::geteuid() };
    let control_dir = config_dir.join(format!("owly-{uid}"));
    let directory = std::fs::symlink_metadata(&control_dir)
        .context("shared daemon owner socket is unavailable; check --daemon-config-dir")?;
    anyhow::ensure!(
        directory.file_type().is_dir()
            && directory.uid() == uid
            && directory.permissions().mode() & 0o777 == 0o700,
        "shared daemon owner socket directory failed ownership or permission checks"
    );
    let socket_path = control_dir.join("control.sock");
    let socket = std::fs::symlink_metadata(&socket_path)
        .context("shared daemon owner socket is unavailable")?;
    anyhow::ensure!(
        socket.file_type().is_socket()
            && socket.uid() == uid
            && socket.permissions().mode() & 0o777 == 0o600,
        "shared daemon owner socket failed ownership or permission checks"
    );

    let mut stream = UnixStream::connect(&socket_path)
        .await
        .context("could not connect to the shared daemon owner socket")?;
    stream.write_all(b"{\"op\":\"issue_owner_code\"}\n").await?;
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).await?;
    let response: serde_json::Value = serde_json::from_slice(&bytes)
        .context("invalid response from shared daemon owner socket")?;
    anyhow::ensure!(
        response["ok"] == true,
        "{}",
        response["error"]
            .as_str()
            .unwrap_or("shared daemon refused to issue an owner code")
    );
    response["code"]
        .as_str()
        .map(str::to_owned)
        .context("shared daemon did not return an owner code")
}

#[cfg(not(unix))]
async fn issue_owner_code(_config_dir: &Path) -> Result<String> {
    bail!("host-owner settings currently require a Unix-domain control socket")
}

async fn exchange_owner_code(http: &reqwest::Client, base_url: &str, code: &str) -> Result<String> {
    let response: serde_json::Value = http
        .post(format!("{base_url}/api/auth/owner/exchange"))
        .timeout(Duration::from_secs(15))
        .json(&serde_json::json!({ "code": code }))
        .send()
        .await
        .context("could not reach the gateway for owner authentication")?
        .error_for_status()
        .context("owner code was rejected by the gateway")?
        .json()
        .await
        .context("invalid owner session response")?;
    response["access_token"]
        .as_str()
        .map(str::to_owned)
        .context("gateway did not return an owner settings token")
}

async fn owner_request(
    http: &reqwest::Client,
    base_url: &str,
    token: &str,
    method: reqwest::Method,
    path: &str,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value> {
    let mut request = http
        .request(method, format!("{base_url}{path}"))
        .timeout(Duration::from_secs(30))
        .bearer_auth(token);
    if let Some(body) = body {
        request = request.json(&body);
    }
    request
        .send()
        .await
        .with_context(|| format!("could not reach the gateway at {path}"))?
        .error_for_status()
        .with_context(|| format!("gateway request failed at {path}"))?
        .json()
        .await
        .with_context(|| format!("invalid gateway response at {path}"))
}

async fn run_auth_action(
    http: &reqwest::Client,
    base_url: &str,
    config_dir: Option<&Path>,
    action: AuthAction,
) -> Result<()> {
    let config_dir = config_dir.context(
        "no daemon config directory is available; pass --daemon-config-dir or set OWLY_DAEMON_CONFIG_DIR",
    )?;
    let key_to_set = match &action {
        AuthAction::Key {
            action: ApiKeyAction::Set { from_env: true },
        } => Some(
            std::env::var("OPENAI_API_KEY")
                .context("OPENAI_API_KEY is not set; omit --from-env to enter the key securely")?,
        ),
        AuthAction::Key {
            action: ApiKeyAction::Set { from_env: false },
        } => {
            let key = Password::new()
                .with_prompt("OpenAI API key")
                .interact()
                .context(
                    "could not read API key securely; use --from-env for non-interactive setup",
                )?;
            anyhow::ensure!(!key.trim().is_empty(), "OpenAI API key cannot be empty");
            Some(key)
        }
        _ => None,
    };
    if let AuthAction::Login { provider }
    | AuthAction::Models { provider }
    | AuthAction::UseModel { provider, .. } = &action
    {
        anyhow::ensure!(
            matches!(
                provider.to_ascii_lowercase().as_str(),
                "openai-codex" | "openai_codex" | "codex"
            ),
            "OAuth and model commands currently support only openai-codex"
        );
    }

    let code = issue_owner_code(config_dir).await?;
    let owner_token = exchange_owner_code(http, base_url, &code).await?;
    let result = async {
        match action {
            AuthAction::Login { .. } => run_codex_login(http, base_url, &owner_token).await,
            AuthAction::Models { .. } => {
                let response = owner_request(
                    http,
                    base_url,
                    &owner_token,
                    reqwest::Method::GET,
                    "/api/providers/openai-codex/models",
                    None,
                )
                .await?;
                println!("{}", serde_json::to_string_pretty(&response)?);
                Ok(())
            }
            AuthAction::UseModel {
                model,
                use_as_default,
                ..
            } => {
                let response = owner_request(
                    http,
                    base_url,
                    &owner_token,
                    reqwest::Method::POST,
                    "/api/providers/openai-codex/model",
                    Some(serde_json::json!({ "model": model, "use_as_default": use_as_default })),
                )
                .await?;
                println!("{}", serde_json::to_string_pretty(&response)?);
                Ok(())
            }
            AuthAction::Key { action } => match action {
                ApiKeyAction::Status => {
                    let response = owner_request(
                        http,
                        base_url,
                        &owner_token,
                        reqwest::Method::GET,
                        "/api/providers/openai-api/credential",
                        None,
                    )
                    .await?;
                    println!("{}", serde_json::to_string_pretty(&response)?);
                    Ok(())
                }
                ApiKeyAction::Verify => {
                    let response = owner_request(
                        http,
                        base_url,
                        &owner_token,
                        reqwest::Method::POST,
                        "/api/providers/openai-api/credential/verify",
                        None,
                    )
                    .await?;
                    println!("{}", serde_json::to_string_pretty(&response)?);
                    Ok(())
                }
                ApiKeyAction::Set { .. } => {
                    let response = owner_request(
                        http,
                        base_url,
                        &owner_token,
                        reqwest::Method::PUT,
                        "/api/providers/openai-api/credential",
                        Some(serde_json::json!({ "api_key": key_to_set.expect("key collected before owner authorization") })),
                    )
                    .await?;
                    println!("{}", serde_json::to_string_pretty(&response)?);
                    Ok(())
                }
                ApiKeyAction::Clear => {
                    let response = owner_request(
                        http,
                        base_url,
                        &owner_token,
                        reqwest::Method::DELETE,
                        "/api/providers/openai-api/credential",
                        None,
                    )
                    .await?;
                    println!("{}", serde_json::to_string_pretty(&response)?);
                    Ok(())
                }
            },
        }
    }
    .await;
    let _ = http
        .post(format!("{base_url}/api/auth/owner/logout"))
        .bearer_auth(&owner_token)
        .send()
        .await;
    result
}

async fn run_codex_login(http: &reqwest::Client, base_url: &str, owner_token: &str) -> Result<()> {
    let flow = owner_request(
        http,
        base_url,
        owner_token,
        reqwest::Method::POST,
        "/api/providers/openai-codex/oauth",
        Some(serde_json::json!({})),
    )
    .await?;
    let id = flow["id"]
        .as_str()
        .context("gateway did not return an authorization flow ID")?
        .to_owned();
    display_codex_flow(&flow);
    match flow["status"].as_str() {
        Some("pending") => {}
        Some(status) => bail!(
            "Codex authorization did not start ({status}): {}",
            flow["error"].as_str().unwrap_or("try again")
        ),
        None => bail!("invalid Codex authorization response"),
    }

    loop {
        tokio::select! {
            signal = tokio::signal::ctrl_c() => {
                signal.context("failed to listen for Ctrl-C")?;
                let _ = owner_request(
                    http,
                    base_url,
                    owner_token,
                    reqwest::Method::DELETE,
                    &format!("/api/providers/openai-codex/oauth/{id}"),
                    None,
                ).await;
                bail!("Codex authorization cancelled");
            }
            _ = tokio::time::sleep(Duration::from_secs(2)) => {
                let flow = owner_request(
                    http,
                    base_url,
                    owner_token,
                    reqwest::Method::GET,
                    &format!("/api/providers/openai-codex/oauth/{id}"),
                    None,
                ).await?;
                match flow["status"].as_str() {
                    Some("pending") => continue,
                    Some("success") => {
                        println!("ChatGPT sign-in completed. Use `owly auth models openai-codex` to review model selection.");
                        return Ok(());
                    }
                    Some(status) => bail!(
                        "Codex authorization ended ({status}): {}",
                        flow["error"].as_str().unwrap_or("try again")
                    ),
                    None => bail!("invalid Codex authorization response"),
                }
            }
        }
    }
}

fn display_codex_flow(flow: &serde_json::Value) {
    if let Some(uri) = flow["verification_uri"].as_str() {
        println!("Open this page to sign in: {uri}");
    }
    if let Some(code) = flow["user_code"].as_str() {
        println!("Enter this code: {code}");
    }
    if let Some(expires) = flow["expires_at"].as_str() {
        println!("Authorization expires at: {expires}");
    }
}

fn authed(req: reqwest::RequestBuilder, token: Option<&str>) -> reqwest::RequestBuilder {
    if let Some(t) = token {
        req.bearer_auth(t)
    } else {
        req
    }
}

async fn run_ws_turn(base_url: &str, token: Option<&str>, prompt: &str) -> Result<String> {
    let ws_base = if let Some(rest) = base_url.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = base_url.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        base_url.to_string()
    };
    let mut request = format!("{ws_base}/ws/chat").into_client_request()?;
    if let Some(token) = token {
        request.headers_mut().insert(
            "Authorization",
            format!("Bearer {token}")
                .parse()
                .context("invalid gateway bearer token")?,
        );
    }
    let (mut ws, _) = tokio_tungstenite::connect_async(request)
        .await
        .context("websocket connect failed")?;
    let payload = serde_json::to_string(&WsClientFrame::Message {
        content: prompt.to_string(),
    })?;
    ws.send(Message::Text(payload.into())).await?;

    let mut streamed = String::new();
    while let Some(msg) = ws.next().await {
        let msg = msg?;
        let text = match msg {
            Message::Text(t) => t.to_string(),
            Message::Close(_) => break,
            _ => continue,
        };
        if let Ok(frame) = serde_json::from_str::<WsServerFrame>(&text) {
            match frame {
                WsServerFrame::Chunk { content } => {
                    print!("{content}");
                    let _ = io::stdout().flush();
                    streamed.push_str(&content);
                }
                WsServerFrame::Done { full_response } => {
                    if streamed.is_empty()
                        && let Some(full) = full_response
                    {
                        println!("{full}");
                        return Ok(full);
                    }
                    if !streamed.is_empty() {
                        println!();
                    }
                    return Ok(streamed);
                }
                WsServerFrame::Error { message } => bail!("{message}"),
                WsServerFrame::ToolCall { .. } | WsServerFrame::ToolResult { .. } => {}
            }
        }
    }
    bail!("WebSocket closed before the chat turn completed")
}

async fn send_chat(
    http: &reqwest::Client,
    base_url: &str,
    token: Option<&str>,
    prompt: &str,
    thread_id: Option<String>,
) -> Result<Option<String>> {
    let resp = authed(http.post(format!("{base_url}/api/chat")), token)
        .json(&ChatRequest {
            message: prompt.to_string(),
            thread_id,
        })
        .send()
        .await?
        .error_for_status()?
        .json::<ChatResponse>()
        .await?;
    let text = resp.response.or(resp.reply).unwrap_or_default();
    println!("{text}");
    Ok(resp.thread_id)
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let config_path = cli
        .client_config
        .clone()
        .or_else(ClientConfig::default_path);
    let daemon_config_dir = cli.daemon_config_dir.clone().or_else(|| {
        config_path
            .as_ref()
            .and_then(|path| path.parent().map(Path::to_path_buf))
    });
    let mut config = match &config_path {
        Some(path) => ClientConfig::load_from(path).map_err(anyhow::Error::msg)?,
        None => ClientConfig::default(),
    };
    let (base_url, token) = resolve_connection(&cli, &config);
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .build()?;

    match cli.command {
        Commands::Pair {
            code,
            client,
            ttl_secs,
        } => {
            let saved_token = if ttl_secs.is_some() {
                login_with_code(&http, &base_url, &code, &client, ttl_secs)
                    .await?
                    .token
            } else {
                let res = http
                    .post(format!("{base_url}/pair"))
                    .header("X-Pairing-Code", code.trim())
                    .send()
                    .await?
                    .error_for_status()?
                    .json::<PairResponse>()
                    .await?;
                res.token.context("server did not return a pairing token")?
            };

            if let Some(path) = &config_path {
                ClientConfig {
                    base_url: base_url.clone(),
                    token: Some(saved_token),
                    client_name: Some(client),
                }
                .save_to(path)
                .map_err(anyhow::Error::msg)?;
                println!(
                    "Paired with {base_url} and saved credentials to {}",
                    path.display()
                );
            } else {
                println!("Paired with {base_url}");
            }
        }
        Commands::Login {
            code,
            client,
            ttl_secs,
        } => {
            let path = config_path
                .as_deref()
                .context("no client configuration path available")?;
            let session = login_with_code(&http, &base_url, &code, &client, ttl_secs).await?;
            config = ClientConfig {
                base_url: base_url.clone(),
                token: Some(session.token),
                client_name: Some(client),
            };
            config.save_to(path).map_err(anyhow::Error::msg)?;
            println!("Logged in to {base_url}");
        }
        Commands::Logout => {
            let token = token
                .as_deref()
                .context("no gateway session is configured")?;
            let response: serde_json::Value = http
                .post(format!("{base_url}/api/auth/logout"))
                .timeout(Duration::from_secs(15))
                .bearer_auth(token)
                .send()
                .await
                .context("could not reach the gateway for logout")?
                .error_for_status()
                .context("gateway logout failed")?
                .json()
                .await
                .context("invalid gateway logout response")?;
            anyhow::ensure!(
                response["logged_out"] == true,
                "gateway did not confirm logout"
            );
            if let Some(path) = config_path.as_deref().filter(|_| {
                config.base_url.trim_end_matches('/') == base_url
                    && config.token.as_deref() == Some(token)
            }) {
                config.token = None;
                config.save_to(path).map_err(anyhow::Error::msg)?;
            }
            println!("Logged out of {base_url}");
        }
        Commands::Status => {
            let val: serde_json::Value =
                authed(http.get(format!("{base_url}/api/status")), token.as_deref())
                    .send()
                    .await?
                    .error_for_status()?
                    .json()
                    .await?;
            println!("{}", serde_json::to_string_pretty(&val)?);
        }
        Commands::Auth { action } => {
            run_auth_action(&http, &base_url, daemon_config_dir.as_deref(), action).await?;
        }
        Commands::Agent {
            message,
            mut thread_id,
            stream,
        } => {
            if let Some(msg) = message {
                if stream {
                    run_ws_turn(&base_url, token.as_deref(), &msg).await?;
                } else if let Some(id) =
                    send_chat(&http, &base_url, token.as_deref(), &msg, thread_id).await?
                {
                    eprintln!("Thread: {id}");
                }
            } else {
                println!("owly interactive mode ({base_url}). Type /quit to exit.");
                let mut line = String::new();
                loop {
                    print!("> ");
                    let _ = io::stdout().flush();
                    line.clear();
                    if io::stdin().read_line(&mut line)? == 0 {
                        break;
                    }
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    if matches!(trimmed, "/quit" | "/exit") {
                        break;
                    }
                    if stream {
                        run_ws_turn(&base_url, token.as_deref(), trimmed).await?;
                    } else {
                        let returned = send_chat(
                            &http,
                            &base_url,
                            token.as_deref(),
                            trimmed,
                            thread_id.clone(),
                        )
                        .await?;
                        thread_id = returned.or(thread_id);
                    }
                }
            }
        }
        Commands::Profile { action } => {
            let mut url = reqwest::Url::parse(&format!("{base_url}/api/profiles"))?;
            let (profile_id, start) = match action {
                ProfileAction::List => (None, false),
                ProfileAction::Show { profile_id } => (Some(profile_id), false),
                ProfileAction::Start { profile_id } => (Some(profile_id), true),
            };
            if let Some(profile_id) = profile_id {
                anyhow::ensure!(
                    !profile_id.is_empty()
                        && profile_id
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'),
                    "invalid skill profile ID"
                );
                let mut segments = url
                    .path_segments_mut()
                    .map_err(|()| anyhow::anyhow!("invalid gateway URL"))?;
                segments.push(&profile_id);
                if start {
                    segments.push("conversations");
                }
            }
            let request = if start { http.post(url) } else { http.get(url) };
            let response = authed(request, token.as_deref()).send().await?;
            if response.status() == reqwest::StatusCode::CONFLICT {
                anyhow::bail!(
                    "The reviewed skill profile is unavailable. Use owly profile show to inspect its requirements."
                );
            }
            let value: serde_json::Value = response.error_for_status()?.json().await?;
            println!("{}", serde_json::to_string_pretty(&value)?);
        }
        Commands::History => {
            let val: serde_json::Value = authed(
                http.get(format!("{base_url}/api/history")),
                token.as_deref(),
            )
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
            println!("{}", serde_json::to_string_pretty(&val)?);
        }
        Commands::Session { thread_id } => {
            let val: serde_json::Value = authed(
                http.get(format!("{base_url}/api/session/{thread_id}")),
                token.as_deref(),
            )
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
            println!("{}", serde_json::to_string_pretty(&val)?);
        }
        Commands::Cost => {
            let val: serde_json::Value =
                authed(http.get(format!("{base_url}/api/cost")), token.as_deref())
                    .send()
                    .await?
                    .error_for_status()?
                    .json()
                    .await?;
            println!("{}", serde_json::to_string_pretty(&val)?);
        }
        Commands::Memory { action } => match action {
            MemoryAction::List { query, category } => {
                let mut req = authed(http.get(format!("{base_url}/api/memory")), token.as_deref());
                if let Some(q) = query {
                    req = req.query(&[("query", q)]);
                }
                if let Some(c) = category {
                    req = req.query(&[("category", c)]);
                }
                let val: serde_json::Value = req.send().await?.error_for_status()?.json().await?;
                println!("{}", serde_json::to_string_pretty(&val)?);
            }
            MemoryAction::Set {
                key,
                content,
                category,
            } => {
                let val: serde_json::Value = authed(
                    http.post(format!("{base_url}/api/memory")),
                    token.as_deref(),
                )
                .json(&MemoryStoreRequest {
                    key,
                    content,
                    category,
                })
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
                println!("{}", serde_json::to_string_pretty(&val)?);
            }
            MemoryAction::Delete { key } => {
                authed(
                    http.delete(format!("{base_url}/api/memory/{key}")),
                    token.as_deref(),
                )
                .send()
                .await?
                .error_for_status()?;
                println!("Deleted memory key: {key}");
            }
        },
        Commands::Cron { action } => match action {
            CronAction::List => {
                let val: serde_json::Value =
                    authed(http.get(format!("{base_url}/api/cron")), token.as_deref())
                        .send()
                        .await?
                        .error_for_status()?
                        .json()
                        .await?;
                println!("{}", serde_json::to_string_pretty(&val)?);
            }
            CronAction::Add {
                schedule,
                command,
                name,
                tz,
            } => {
                let val: serde_json::Value =
                    authed(http.post(format!("{base_url}/api/cron")), token.as_deref())
                        .json(&CronAddRequest {
                            name,
                            schedule,
                            command,
                            tz,
                        })
                        .send()
                        .await?
                        .error_for_status()?
                        .json()
                        .await?;
                println!("{}", serde_json::to_string_pretty(&val)?);
            }
            CronAction::Delete { id } => {
                authed(
                    http.delete(format!("{base_url}/api/cron/{id}")),
                    token.as_deref(),
                )
                .send()
                .await?
                .error_for_status()?;
                println!("Deleted cron job: {id}");
            }
        },
        Commands::Config { action } => match action {
            ConfigAction::Memory | ConfigAction::SetMemory { .. } => {
                let url = format!("{base_url}/api/settings/memory");
                let request = match action {
                    ConfigAction::SetMemory { backend, revision } => http
                        .patch(url)
                        .json(&serde_json::json!({ "backend": backend, "revision": revision })),
                    _ => http.get(url),
                };
                let response = authed(request, token.as_deref()).send().await?;
                if response.status() == reqwest::StatusCode::CONFLICT {
                    anyhow::bail!("Configuration changed. Run owly config memory before retrying.");
                }
                let val: serde_json::Value = response.error_for_status()?.json().await?;
                println!("{}", serde_json::to_string_pretty(&val)?);
            }
            ConfigAction::Get => {
                let val: serde_json::Value =
                    authed(http.get(format!("{base_url}/api/config")), token.as_deref())
                        .send()
                        .await?
                        .error_for_status()?
                        .json()
                        .await?;
                println!("{}", serde_json::to_string_pretty(&val)?);
            }
            ConfigAction::Set { file } => {
                let body = if file.as_os_str() == "-" {
                    let mut content = String::new();
                    io::stdin()
                        .read_to_string(&mut content)
                        .context("read TOML from stdin")?;
                    content
                } else {
                    std::fs::read_to_string(&file)
                        .with_context(|| format!("read TOML from {}", file.display()))?
                };
                let val: serde_json::Value = authed(
                    http.put(format!("{base_url}/api/config"))
                        .header(reqwest::header::CONTENT_TYPE, "text/plain; charset=utf-8")
                        .body(body),
                    token.as_deref(),
                )
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
                println!("{}", serde_json::to_string_pretty(&val)?);
            }
        },
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_set_accepts_a_toml_file() {
        Cli::try_parse_from(["owly", "config", "set", "--file", "fixture.toml"])
            .expect("replacement TOML must come from an explicit file or stdin");
    }

    #[test]
    fn exposes_bounded_gateway_login_and_logout() {
        Cli::try_parse_from(["owly", "login", "--code", "123456"])
            .expect("login must use the bounded gateway session handshake");
        Cli::try_parse_from(["owly", "logout"])
            .expect("logout must revoke the active gateway session");
    }

    #[test]
    fn exposes_owner_scoped_codex_setup_and_model_actions() {
        Cli::try_parse_from(["owly", "auth", "login", "openai-codex"])
            .expect("Codex sign-in must use the positional provider form");
        Cli::try_parse_from(["owly", "auth", "models", "codex"])
            .expect("Codex model listing must be available through the thin CLI");
        Cli::try_parse_from([
            "owly",
            "auth",
            "use-model",
            "openai-codex",
            "gpt-6.1-sol",
            "--use-as-default",
        ])
        .expect("model application must support an explicit provider switch");
    }

    #[test]
    fn exposes_owner_scoped_openai_api_key_actions() {
        Cli::try_parse_from(["owly", "auth", "key", "status"])
            .expect("API-key status must be available through the thin CLI");
        Cli::try_parse_from(["owly", "auth", "key", "verify"])
            .expect("API-key verification must be available through the thin CLI");
        Cli::try_parse_from(["owly", "auth", "key", "set"])
            .expect("API-key setup must prompt without echo by default");
        Cli::try_parse_from(["owly", "auth", "key", "set", "--from-env"])
            .expect("non-interactive API-key setup must explicitly use the environment");
        Cli::try_parse_from(["owly", "auth", "key", "clear"])
            .expect("API key removal must be available through the thin CLI");
    }
}
