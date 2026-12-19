//! Servidor local da IDE web (ADR 0005).
//!
//! Escuta só em `127.0.0.1`, exige Bearer por sessão nas APIs (shell público),
//! confere `Host` e `Origin`,
//! e repassa ao socket JSON local apenas uma allowlist de métodos. HTTP/1.1
//! mínimo sobre `std::net`: `hyper` só existe no lockfile como dependência
//! transitiva, e promovê-la a direta exigiria alterar o `Cargo.lock`. Eventos
//! saem por SSE (`GET /api/events`); WebSocket exigiria crate novo.

mod backend;
mod http;

use std::fmt;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

pub use backend::SocketBackend;
use http::Response;

pub const MAX_BODY_BYTES: usize = 256 * 1024;
// 16 MiB of image bytes encoded as base64 plus the JSON envelope.
const MAX_ATTACHMENT_BODY_BYTES: usize = 24 * 1024 * 1024;
const MAX_HEAD_BYTES: usize = 16 * 1024;
const MAX_CONNECTIONS: usize = 64;
const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// Slowloris: cada leitura tem `IO_TIMEOUT`, mas o conjunto tem prazo absoluto.
/// Conservador para loopback: um navegador envia o cabeçalho em milissegundos.
const HEAD_DEADLINE: Duration = Duration::from_secs(10);
/// Corpo de até 24 MiB (anexo) em loopback; 60 s cobre clientes lentos legítimos.
const BODY_DEADLINE: Duration = Duration::from_secs(60);
const DRAIN_LIMIT: u64 = 1024 * 1024;

const INDEX_HTML: &str = include_str!("static/index.html");
const APP_JS: &str = include_str!("static/app.js");
const LIB_JS: &str = include_str!("static/lib.js");
const I18N_JS: &str = include_str!("static/i18n.js");
const STYLE_CSS: &str = include_str!("static/style.css");

/// Métodos da API JSON que a IDE pode chamar. Lista explícita, sem prefixos:
/// um método novo na API não fica exposto por acidente. Fora daqui, de
/// propósito: `agent.send_keys` (teclas cruas), `pane.*`, `server.*`,
/// `command.invoke` e os hooks `learn.claude_*`.
const ALLOWED_METHODS: &[&str] = &[
    "session.snapshot",
    "attention.get",
    "attention.mark_seen",
    "usage.snapshot",
    "route.preview",
    "knowledge.request",
    "history.search",
    "history.resolve",
    "learn.list",
    "learn.status",
    "cron.add",
    "cron.preview",
    "cron.list",
    "cron.get",
    "cron.edit",
    "cron.pause",
    "cron.run",
    "cron.rm",
    "cron.runs",
    "cron.log",
    "cron.doctor",
    "agent.list",
    "agent.get",
    "agent.read",
    "agent.explain",
    "agent.rename",
    "agent.start",
    "agent.prompt",
    "queue.enqueue",
    "queue.list",
    "queue.pause",
    "queue.resume",
    "queue.cancel",
    "attachment.stage",
    "agent.wait",
];

/// Eventos repassados por `/api/events` (`events.subscribe`).
const EVENT_SUBSCRIPTIONS: &[&str] = &[
    "workspace.created",
    "workspace.updated",
    "workspace.renamed",
    "workspace.closed",
    "tab.created",
    "tab.closed",
    "pane.created",
    "pane.closed",
    "pane.updated",
    "pane.exited",
    "pane.agent_detected",
    "layout.updated",
];

pub type EventLines = Box<dyn Iterator<Item = io::Result<String>> + Send>;

/// Ponte para o socket local da API. Os testes usam um fake.
pub trait Backend: Send + Sync + 'static {
    /// `InvalidInput` vira 400; qualquer outro erro vira 502 sem detalhes.
    fn call(&self, request: Value) -> io::Result<Value>;
    fn subscribe(&self, subscriptions: Value) -> io::Result<EventLines>;
}

pub struct IdeConfig {
    pub bind: SocketAddr,
    /// Prazo total para receber a linha de requisição e os cabeçalhos.
    pub head_deadline: Duration,
    /// Prazo total para receber o corpo depois dos cabeçalhos.
    pub body_deadline: Duration,
}

impl IdeConfig {
    pub fn loopback(port: u16) -> Self {
        Self {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            head_deadline: HEAD_DEADLINE,
            body_deadline: BODY_DEADLINE,
        }
    }
}

struct Shared {
    backend: Arc<dyn Backend>,
    token: String,
    port: u16,
    head_deadline: Duration,
    body_deadline: Duration,
    stop: AtomicBool,
    connections: AtomicUsize,
}

pub struct IdeServer {
    shared: Arc<Shared>,
    addr: SocketAddr,
}

impl fmt::Debug for IdeServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IdeServer")
            .field("addr", &self.addr)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl IdeServer {
    pub fn start(config: IdeConfig, backend: Arc<dyn Backend>) -> io::Result<Self> {
        if config.bind.ip() != IpAddr::V4(Ipv4Addr::LOCALHOST) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the IDE server only listens on 127.0.0.1",
            ));
        }
        let listener = TcpListener::bind(config.bind)?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared {
            backend,
            token: generate_token()?,
            port: addr.port(),
            head_deadline: config.head_deadline,
            body_deadline: config.body_deadline,
            stop: AtomicBool::new(false),
            connections: AtomicUsize::new(0),
        });
        let accept_shared = shared.clone();
        std::thread::Builder::new()
            .name("ide-accept".into())
            .spawn(move || accept_loop(listener, accept_shared))?;
        Ok(Self { shared, addr })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn token(&self) -> &str {
        &self.shared.token
    }

    /// URL de entrada: o fragmento não é enviado no HTTP; a página o captura em
    /// sessionStorage e remove da barra antes de chamar a API com Bearer.
    pub fn url(&self) -> String {
        format!("http://{}/#t={}", self.addr, self.token())
    }
}

impl Drop for IdeServer {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // Acorda o accept bloqueado.
        let _ = TcpStream::connect(self.addr);
    }
}

fn generate_token() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    fill_random(&mut bytes)?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

#[cfg(unix)]
fn fill_random(bytes: &mut [u8]) -> io::Result<()> {
    std::fs::File::open("/dev/urandom")?.read_exact(bytes)
}

#[cfg(not(unix))]
fn fill_random(bytes: &mut [u8]) -> io::Result<()> {
    // `RandomState` é semeado pelo RNG do sistema operacional.
    use std::hash::{BuildHasher, Hasher, RandomState};
    for (index, chunk) in bytes.chunks_mut(8).enumerate() {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_usize(index);
        chunk.copy_from_slice(&hasher.finish().to_le_bytes()[..chunk.len()]);
    }
    Ok(())
}

/// Compara em tempo constante em relação ao conteúdo: ambos viram SHA-256
/// (comprimento fixo) antes do OR-fold dos bytes.
fn token_matches(expected: &str, provided: &str) -> bool {
    let a = Sha256::digest(expected.as_bytes());
    let b = Sha256::digest(provided.as_bytes());
    a.iter()
        .zip(b.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

struct ConnectionGuard(Arc<Shared>);

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.0.connections.fetch_sub(1, Ordering::SeqCst);
    }
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>) {
    for stream in listener.incoming() {
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(mut stream) = stream else { continue };
        if shared.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            shared.connections.fetch_sub(1, Ordering::SeqCst);
            let _ = http::write_response(&mut stream, &Response::text(503, "busy"));
            continue;
        }
        let guard = ConnectionGuard(shared.clone());
        let shared = shared.clone();
        let spawned = std::thread::Builder::new()
            .name("ide-conn".into())
            .spawn(move || {
                let _guard = guard;
                let _ = handle_connection(stream, &shared);
            });
        if spawned.is_err() {
            // `guard` foi movido para a closure descartada e já liberou o slot.
            continue;
        }
    }
}

enum Route {
    Index,
    AppJs,
    LibJs,
    I18nJs,
    Favicon,
    StyleCss,
    Rpc,
    Events,
    Attention,
}

impl Route {
    /// (rota, verbo exigido)
    fn find(path: &str) -> Option<(Self, &'static str)> {
        match path {
            "/" => Some((Self::Index, "GET")),
            "/app.js" => Some((Self::AppJs, "GET")),
            "/lib.js" => Some((Self::LibJs, "GET")),
            "/i18n.js" => Some((Self::I18nJs, "GET")),
            "/favicon.ico" => Some((Self::Favicon, "GET")),
            "/style.css" => Some((Self::StyleCss, "GET")),
            "/api/rpc" => Some((Self::Rpc, "POST")),
            "/api/events" => Some((Self::Events, "GET")),
            "/api/attention" => Some((Self::Attention, "GET")),
            _ => None,
        }
    }
}

fn handle_connection(mut stream: TcpStream, shared: &Shared) -> io::Result<()> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let outcome = serve(&mut stream, shared);
    if let Err(response) = outcome {
        http::write_response(&mut stream, &response)?;
        // Esvazia o que o cliente ainda envia para o RST não apagar a resposta.
        let _ = stream.shutdown(std::net::Shutdown::Write);
        let _ = io::copy(&mut (&stream).take(DRAIN_LIMIT), &mut io::sink());
    }
    Ok(())
}

/// `Err` é uma resposta de recusa a escrever antes de fechar.
fn serve(stream: &mut TcpStream, shared: &Shared) -> Result<(), Response> {
    let head = http::read_head(
        stream,
        MAX_HEAD_BYTES,
        Instant::now() + shared.head_deadline,
        IO_TIMEOUT,
    )?;
    let request = head.request;

    if !host_allowed(request.header("host"), shared.port) {
        return Err(Response::text(403, "forbidden host"));
    }
    let Some((route, verb)) = Route::find(request.path()) else {
        return Err(Response::text(404, "not found"));
    };
    if request.method != verb {
        return Err(Response::text(405, "method not allowed"));
    }
    if let Some(origin) = request.header("origin") {
        if !origin_allowed(origin, shared.port) {
            return Err(Response::text(403, "forbidden origin"));
        }
    }
    let bearer_ok = request
        .header("authorization")
        .and_then(bearer)
        .is_some_and(|provided| token_matches(&shared.token, provided));
    // Static shell contains no session data. Explicit Bearer is also the CSRF
    // boundary: cross-origin scripts cannot set Authorization without preflight.
    // No CORS approval and no ambient cookie/query authentication.
    let public_shell = matches!(
        route,
        Route::Index
            | Route::AppJs
            | Route::LibJs
            | Route::I18nJs
            | Route::StyleCss
            | Route::Favicon
    );
    if !public_shell && !bearer_ok {
        return Err(Response::text(401, "unauthorized"));
    }

    let max = if matches!(route, Route::Rpc) {
        MAX_ATTACHMENT_BODY_BYTES
    } else {
        MAX_BODY_BYTES
    };
    let body = http::read_body(
        stream,
        &request,
        head.leftover,
        max,
        Instant::now() + shared.body_deadline,
        IO_TIMEOUT,
    )?;
    let response = match route {
        Route::Index => Response::html(INDEX_HTML),
        Route::AppJs => Response::javascript(APP_JS),
        Route::LibJs => Response::javascript(LIB_JS),
        Route::I18nJs => Response::javascript(I18N_JS),
        // Não há favicon distribuído: 204 evita um 404 automático do navegador.
        Route::Favicon => Response::text(204, ""),
        Route::StyleCss => Response::css(STYLE_CSS),
        Route::Rpc => rpc(shared, &body),
        Route::Attention => attention(shared),
        Route::Events => return events(stream, shared),
    };
    http::write_response(stream, &response).map_err(|_| Response::none())
}

fn bearer(value: &str) -> Option<&str> {
    let (scheme, token) = value.split_once(' ')?;
    scheme
        .eq_ignore_ascii_case("bearer")
        .then_some(token.trim())
}

fn host_allowed(host: Option<&str>, port: u16) -> bool {
    let Some(host) = host else { return false };
    let host = host.to_ascii_lowercase();
    host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}")
}

fn origin_allowed(origin: &str, port: u16) -> bool {
    let origin = origin.to_ascii_lowercase();
    origin == format!("http://127.0.0.1:{port}") || origin == format!("http://localhost:{port}")
}

fn backend_failure(error: &io::Error) -> Response {
    if error.kind() == io::ErrorKind::InvalidInput {
        Response::text(400, "invalid request")
    } else {
        // Sem detalhes: caminhos de socket e mensagens internas ficam fora da resposta.
        Response::text(502, "backend unavailable")
    }
}

fn rpc(shared: &Shared, body: &[u8]) -> Response {
    let Ok(Value::Object(mut object)) = serde_json::from_slice::<Value>(body) else {
        if body.len() > MAX_BODY_BYTES {
            return Response::text(413, "payload too large");
        }
        return Response::text(400, "invalid request");
    };
    let (Some(Value::String(id)), Some(Value::String(method))) =
        (object.remove("id"), object.remove("method"))
    else {
        return Response::text(400, "invalid request");
    };
    let max = if method == "attachment.stage" {
        MAX_ATTACHMENT_BODY_BYTES
    } else {
        MAX_BODY_BYTES
    };
    if body.len() > max {
        return Response::text(413, "payload too large");
    }
    if !ALLOWED_METHODS.contains(&method.as_str()) {
        return Response::text(403, "method not allowed");
    }
    let params = object.remove("params").unwrap_or_else(|| json!({}));
    // Só id/method/params seguem adiante; chaves extras são descartadas.
    match shared
        .backend
        .call(json!({"id": id, "method": method, "params": params}))
    {
        Ok(value) => Response::json(200, &value),
        Err(error) => backend_failure(&error),
    }
}

fn attention(shared: &Shared) -> Response {
    use crate::api::schema::{ResponseResult, SuccessResponse};
    use crate::attention::{reduce, SeenCompletions};

    // Servidor atual: o "visto" mora nele (`attention.get`).
    let request = json!({"id": "ide:attention", "method": "attention.get", "params": {}});
    match shared.backend.call(request) {
        Ok(value) => {
            if value.pointer("/error/code").and_then(Value::as_str) != Some("invalid_request") {
                return match serde_json::from_value::<SuccessResponse>(value) {
                    Ok(SuccessResponse {
                        result: ResponseResult::AttentionList { entries },
                        ..
                    }) => match serde_json::to_value(entries) {
                        Ok(value) => Response::json(200, &value),
                        Err(_) => Response::text(502, "backend unavailable"),
                    },
                    _ => Response::text(502, "backend unavailable"),
                };
            }
        }
        Err(error) => return backend_failure(&error),
    }

    // Servidor antigo sem `attention.get`: sem "visto", toda conclusão conta como não vista.
    let request = json!({"id": "ide:attention", "method": "session.snapshot", "params": {}});
    let value = match shared.backend.call(request) {
        Ok(value) => value,
        Err(error) => return backend_failure(&error),
    };
    match serde_json::from_value::<SuccessResponse>(value) {
        Ok(SuccessResponse {
            result: ResponseResult::SessionSnapshot { snapshot },
            ..
        }) => {
            let entries = reduce(&snapshot.agents, &SeenCompletions::default());
            match serde_json::to_value(entries) {
                Ok(value) => Response::json(200, &value),
                Err(_) => Response::text(502, "backend unavailable"),
            }
        }
        _ => Response::text(502, "backend unavailable"),
    }
}

fn events(stream: &mut TcpStream, shared: &Shared) -> Result<(), Response> {
    let subscriptions: Vec<Value> = EVENT_SUBSCRIPTIONS
        .iter()
        .map(|kind| json!({"type": kind}))
        .collect();
    let lines = shared
        .backend
        .subscribe(json!(subscriptions))
        .map_err(|error| backend_failure(&error))?;
    http::write_sse_head(stream).map_err(|_| Response::none())?;
    // Fluxo de longa duração. O backend devolve `TimedOut`/`WouldBlock` quando
    // fica ocioso; cada tick vira um comentário SSE, cuja escrita falha quando
    // o cliente já saiu e assim libera o slot e a assinatura IPC.
    for line in lines {
        if shared.stop.load(Ordering::SeqCst) {
            break;
        }
        let line = match line {
            Ok(line) => line,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
                ) =>
            {
                if stream.write_all(b": keepalive\r\n\r\n").is_err() || stream.flush().is_err() {
                    break;
                }
                continue;
            }
            Err(_) => break,
        };
        if line.contains(['\r', '\n']) {
            continue;
        }
        if write!(stream, "data: {line}\r\n\r\n").is_err() || stream.flush().is_err() {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
