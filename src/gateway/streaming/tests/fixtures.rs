//! A controlled loopback provider. Each SSE write is gated by the test, so
//! receiving a chunk before the test releases completion proves real streaming.

use crate::{
    config::Config,
    gateway,
    security::{
        employee_sessions::EmployeeSessions, owner_access::OwnerAccess, pairing::PairingGuard,
    },
};
use axum::{
    Json, Router,
    body::{Body, Bytes},
    response::IntoResponse,
    routing::post,
};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::{net::SocketAddr, sync::Arc, time::Duration};
use tempfile::TempDir;
use tokio::{
    net::{TcpListener, TcpStream},
    sync::{mpsc, watch},
    time::timeout,
};
use tokio_stream::wrappers::ReceiverStream;
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream, connect_async,
    tungstenite::{Error, Message, client::IntoClientRequest},
};

const LIMIT: Duration = Duration::from_secs(10);

pub struct Upstream {
    pub request: Value,
    body: mpsc::Sender<Result<Bytes, std::io::Error>>,
}

impl Upstream {
    pub async fn send(&self, bytes: impl Into<Bytes>) {
        self.body.send(Ok(bytes.into())).await.unwrap();
    }

    pub async fn event(&self, json: Value) {
        self.send(format!("data: {json}\r\n\r\n")).await;
    }

    pub async fn text(&self, text: &str) {
        self.event(json!({"choices":[{"delta":{"content":text}}]}))
            .await;
    }

    pub async fn done(&self) {
        self.send("data: [DONE]\n\n").await;
    }

    pub async fn cancelled(&self) {
        timeout(LIMIT, self.body.closed())
            .await
            .expect("upstream request still running");
    }
}

pub async fn serve(app: Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    addr
}

pub struct Fixture {
    pub config: Config,
    pub sessions: Arc<EmployeeSessions>,
    pub owner: Arc<OwnerAccess>,
    upstream: mpsc::UnboundedReceiver<Upstream>,
    _key: crate::environment::test::ScopedVar,
    _dir: TempDir,
}

impl Fixture {
    pub async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (pending, upstream) = mpsc::unbounded_channel();
        let handler = move |Json(request): Json<Value>| async move {
            if request["stream"] != true {
                return Json(json!({"choices":[{"message":{"content":"legacy"}}]})).into_response();
            }
            let (body, rx) = mpsc::channel(16);
            pending.send(Upstream { request, body }).unwrap();
            (
                [("content-type", "text/event-stream")],
                Body::from_stream(ReceiverStream::new(rx)),
            )
                .into_response()
        };
        let addr = serve(
            Router::new()
                .route("/chat/completions", post(handler.clone()))
                .route("/responses", post(handler)),
        )
        .await;
        let mut config = Config {
            config_path: dir.path().join("config.toml"),
            workspace_dir: dir.path().join("workspace"),
            api_url: Some(format!("http://{addr}")),
            api_key: Some("owly_test_credential".into()),
            default_provider: Some("openai".into()),
            default_model: Some("owly_test_model".into()),
            ..Config::default()
        };
        config.browser.enabled = false;
        config.memory.backend = "none".into();
        config.memory.auto_save = false;
        config.agent.self_learning = false;
        std::fs::create_dir_all(&config.workspace_dir).unwrap();
        Self {
            config,
            upstream,
            sessions: Arc::new(EmployeeSessions::open(dir.path()).unwrap()),
            owner: Arc::new(OwnerAccess::new()),
            _key: crate::environment::test::scoped_set_var(
                "OPENAI_API_KEY",
                "owly_test_credential",
            ),
            _dir: dir,
        }
    }

    pub async fn shared(&self) -> SocketAddr {
        serve(gateway::shared::router(
            self.sessions.clone(),
            self.owner.clone(),
            self.config.clone(),
        ))
        .await
    }

    pub async fn local(&self) -> (SocketAddr, watch::Sender<bool>) {
        let (tx, mut address) = watch::channel(None);
        let (shutdown, rx) = watch::channel(false);
        let config = self.config.clone();
        let pairing = Arc::new(PairingGuard::new(true, &["owly_local".into()]));
        tokio::spawn(async move {
            gateway::run_daemon_gateway("127.0.0.1", 0, config, pairing, true, tx, rx)
                .await
                .unwrap();
        });
        timeout(LIMIT, address.changed()).await.unwrap().unwrap();
        let addr = address.borrow().unwrap();
        (addr, shutdown)
    }

    pub fn employee(&self) -> String {
        let invite = self.sessions.invite(None).unwrap().unwrap();
        self.sessions
            .redeem(&invite.code, "owly_test", 600)
            .unwrap()
            .unwrap()
            .0
    }

    pub async fn next(&mut self) -> Upstream {
        timeout(LIMIT, self.upstream.recv())
            .await
            .expect("provider never called")
            .unwrap()
    }
}

pub struct Client {
    pub addr: SocketAddr,
    pub token: String,
    http: reqwest::Client,
}

impl Client {
    pub fn new(addr: SocketAddr, token: impl Into<String>) -> Self {
        Self {
            addr,
            token: token.into(),
            http: reqwest::Client::builder()
                .no_proxy()
                .timeout(LIMIT)
                .build()
                .unwrap(),
        }
    }

    pub async fn get(&self, path: &str) -> reqwest::Response {
        self.http
            .get(format!("http://{}{path}", self.addr))
            .bearer_auth(&self.token)
            .send()
            .await
            .unwrap()
    }

    pub async fn json(&self, path: &str) -> Value {
        self.get(path)
            .await
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    pub async fn post(&self, body: Value) -> reqwest::Response {
        self.http
            .post(format!("http://{}/api/chat", self.addr))
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .unwrap()
    }

    pub async fn socket(&self, path: &str) -> Result<Socket, Error> {
        let mut req = format!("ws://{}{path}", self.addr)
            .into_client_request()
            .unwrap();
        req.headers_mut().insert(
            "authorization",
            format!("Bearer {}", self.token).parse().unwrap(),
        );
        let (ws, _) = timeout(LIMIT, connect_async(req)).await.unwrap()?;
        Ok(Socket { ws, seq: 0 })
    }

    pub async fn turn(&self, content: &str, thread: Option<&str>) -> Socket {
        let mut socket = self.socket("/ws/chat/stream").await.unwrap();
        socket
            .send(json!({"type":"message","content":content,"thread_id":thread}))
            .await;
        socket
    }

    pub async fn rejected(&self) {
        assert!(
            matches!(self.socket("/ws/chat/stream").await, Err(Error::Http(response)) if response.status()==401)
        );
    }
}

pub struct Socket {
    pub ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    seq: usize,
}

impl Socket {
    pub async fn send(&mut self, body: Value) {
        self.ws
            .send(Message::Text(body.to_string().into()))
            .await
            .unwrap();
    }

    pub async fn read(&mut self) -> Value {
        let msg = timeout(LIMIT, self.ws.next())
            .await
            .expect("missing frame")
            .unwrap()
            .unwrap();
        serde_json::from_str(msg.to_text().unwrap()).unwrap()
    }

    pub async fn frame(&mut self, kind: &str) -> Value {
        let frame = self.read().await;
        assert_eq!(frame["type"], kind, "{frame}");
        assert_eq!(frame["v"], 1);
        assert_eq!(frame["seq"], self.seq);
        self.seq += 1;
        if matches!(kind, "done" | "error") {
            assert!(matches!(
                timeout(LIMIT, self.ws.next()).await.unwrap(),
                Some(Ok(Message::Close(_)))
            ));
        }
        frame
    }
}
