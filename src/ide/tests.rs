use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

use super::{Backend, EventLines, IdeConfig, IdeServer, MAX_BODY_BYTES};

#[derive(Default)]
struct FakeBackend {
    calls: Mutex<Vec<Value>>,
}

impl Backend for FakeBackend {
    fn call(&self, request: Value) -> std::io::Result<Value> {
        self.calls.lock().unwrap().push(request.clone());
        Ok(json!({"id": request["id"], "result": {"type": "fake"}}))
    }

    fn subscribe(&self, _subscriptions: Value) -> std::io::Result<EventLines> {
        let lines = vec![
            Ok(r#"{"result":{"type":"subscription_started"}}"#.to_string()),
            Ok(r#"{"event":"workspace_renamed"}"#.to_string()),
        ];
        Ok(Box::new(lines.into_iter()))
    }
}

struct Harness {
    server: IdeServer,
    backend: Arc<FakeBackend>,
}

impl Harness {
    fn new() -> Self {
        let backend = Arc::new(FakeBackend::default());
        let server = IdeServer::start(IdeConfig::loopback(0), backend.clone()).unwrap();
        Self { server, backend }
    }

    fn addr(&self) -> SocketAddr {
        self.server.addr()
    }

    fn host(&self) -> String {
        format!("127.0.0.1:{}", self.addr().port())
    }

    fn origin(&self) -> String {
        format!("http://{}", self.host())
    }

    /// Sends raw bytes and returns (status, lowercase-header block, body).
    fn raw(&self, request: &[u8]) -> (u16, String, String) {
        let mut stream = TcpStream::connect(self.addr()).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        // The server may answer and close before reading everything (413/431).
        let _ = stream.write_all(request);
        let mut out = Vec::new();
        let _ = stream.read_to_end(&mut out);
        let text = String::from_utf8_lossy(&out).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let status = head
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        (status, head.to_lowercase(), body.to_string())
    }

    fn request(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, String)],
        body: &str,
    ) -> (u16, String, String) {
        let mut req = format!("{method} {path} HTTP/1.1\r\n");
        for (name, value) in headers {
            req.push_str(&format!("{name}: {value}\r\n"));
        }
        req.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
        self.raw(req.as_bytes())
    }

    fn good_headers(&self) -> Vec<(&'static str, String)> {
        vec![
            ("Host", self.host()),
            ("Origin", self.origin()),
            ("Authorization", format!("Bearer {}", self.server.token())),
        ]
    }

    fn cookie_headers(&self) -> Vec<(&'static str, String)> {
        vec![
            ("Host", self.host()),
            ("Cookie", format!("mercury_ide={}", self.server.token())),
        ]
    }

    fn rpc(&self, headers: &[(&str, String)], body: &str) -> (u16, String, String) {
        self.request("POST", "/api/rpc", headers, body)
    }
}

#[test]
fn queue_methods_require_auth_csrf_and_keep_the_ordinary_body_budget() {
    let h = Harness::new();
    for method in [
        "queue.enqueue",
        "queue.list",
        "queue.pause",
        "queue.resume",
        "queue.cancel",
    ] {
        let body = json!({"id":"q", "method":method,"params":{"queue_id":"queue-1"}}).to_string();
        assert_eq!(h.rpc(&[("Host", h.host())], &body).0, 401);
        assert_eq!(h.rpc(&h.cookie_headers(), &body).0, 403);
        let mut headers = h.cookie_headers();
        headers.push(("X-Mercury-IDE", "1".into()));
        assert_eq!(h.rpc(&headers, &body).0, 200, "{method}");
        let huge = json!({"id":"q", "method":method,"params":{"text":"x".repeat(MAX_BODY_BYTES)}})
            .to_string();
        assert_eq!(h.rpc(&headers, &huge).0, 413);
    }
    assert_eq!(h.backend.calls.lock().unwrap().len(), 5);
    assert_eq!(
        h.rpc(
            &h.good_headers(),
            r#"{"id":"q","method":"queue.retry","params":{}}"#
        )
        .0,
        403
    );
}

const SNAPSHOT: &str = r#"{"id":"1","method":"session.snapshot","params":{}}"#;

#[test]
fn missing_token_is_401() {
    let h = Harness::new();
    let headers = vec![("Host", h.host()), ("Origin", h.origin())];
    let (status, _, _) = h.rpc(&headers, SNAPSHOT);
    assert_eq!(status, 401);
    assert!(h.backend.calls.lock().unwrap().is_empty());
}

#[test]
fn wrong_token_is_401() {
    let h = Harness::new();
    let headers = vec![
        ("Host", h.host()),
        ("Origin", h.origin()),
        ("Authorization", "Bearer nope".to_string()),
    ];
    let (status, _, _) = h.rpc(&headers, SNAPSHOT);
    assert_eq!(status, 401);
    assert!(h.backend.calls.lock().unwrap().is_empty());
}

#[test]
fn token_with_correct_prefix_but_longer_is_401() {
    let h = Harness::new();
    let headers = vec![
        ("Host", h.host()),
        ("Authorization", format!("Bearer {}x", h.server.token())),
    ];
    assert_eq!(h.rpc(&headers, SNAPSHOT).0, 401);
}

#[test]
fn wrong_origin_is_403() {
    let h = Harness::new();
    for origin in ["http://evil.example", "null", "http://127.0.0.1:1"] {
        let mut headers = h.good_headers();
        headers[1] = ("Origin", origin.to_string());
        let (status, _, _) = h.rpc(&headers, SNAPSHOT);
        assert_eq!(status, 403, "origin {origin}");
    }
    assert!(h.backend.calls.lock().unwrap().is_empty());
}

#[test]
fn wrong_host_is_403_even_with_valid_token() {
    let h = Harness::new();
    for host in ["evil.example", "evil.example:80", "127.0.0.1:1"] {
        let mut headers = h.good_headers();
        headers[0] = ("Host", host.to_string());
        let (status, _, _) = h.rpc(&headers, SNAPSHOT);
        assert_eq!(status, 403, "host {host}");
    }
    // Missing Host header entirely.
    let (status, _, _) = h.raw(b"GET / HTTP/1.1\r\n\r\n");
    assert_eq!(status, 403);
    assert!(h.backend.calls.lock().unwrap().is_empty());
}

#[test]
fn localhost_host_and_origin_are_accepted() {
    let h = Harness::new();
    let port = h.addr().port();
    let headers = vec![
        ("Host", format!("localhost:{port}")),
        ("Origin", format!("http://localhost:{port}")),
        ("Authorization", format!("Bearer {}", h.server.token())),
    ];
    assert_eq!(h.rpc(&headers, SNAPSHOT).0, 200);
}

#[test]
fn method_outside_allowlist_is_403_and_never_reaches_backend() {
    let h = Harness::new();
    for method in [
        "server.stop",
        "pane.send_text",
        "command.invoke",
        "workspace.close",
        "events.subscribe",
        "agentx.list",
        "queue.enqueues",
        "queue",
        "cron",
        "",
    ] {
        let body = json!({"id": "1", "method": method, "params": {}}).to_string();
        let (status, _, _) = h.rpc(&h.good_headers(), &body);
        assert_eq!(status, 403, "method {method:?}");
    }
    assert!(h.backend.calls.lock().unwrap().is_empty());
}

#[test]
fn malformed_rpc_body_is_400() {
    let h = Harness::new();
    for body in [
        "not json",
        "[]",
        r#"{"id":"1"}"#,
        r#"{"id":"1","method":3}"#,
    ] {
        assert_eq!(h.rpc(&h.good_headers(), body).0, 400, "body {body}");
    }
}

#[test]
fn unknown_route_is_404_and_wrong_verb_is_405() {
    let h = Harness::new();
    assert_eq!(h.request("GET", "/nope", &h.good_headers(), "").0, 404);
    assert_eq!(h.request("GET", "/api/rpc", &h.good_headers(), "").0, 405);
    for verb in ["PUT", "DELETE", "PATCH", "TRACE", "OPTIONS"] {
        let (status, head, _) = h.request(verb, "/api/rpc", &h.good_headers(), "");
        assert_eq!(status, 405, "{verb}");
        assert!(!head.contains("access-control-"), "{verb}: {head}");
    }
    assert_eq!(h.request("POST", "/", &h.good_headers(), "").0, 405);
}

#[test]
fn oversized_body_is_413() {
    let h = Harness::new();
    let body = "x".repeat(MAX_BODY_BYTES + 1);
    let (status, _, _) = h.rpc(&h.good_headers(), &body);
    assert_eq!(status, 413);
    assert!(h.backend.calls.lock().unwrap().is_empty());
}

#[test]
fn attachment_upload_has_a_specific_large_body_limit() {
    use base64::Engine as _;
    let h = Harness::new();
    let mut data = b"\x89PNG\r\n\x1a\n".to_vec();
    data.resize(16 * 1024 * 1024, 0);
    let encoded = base64::engine::general_purpose::STANDARD.encode(data);
    let body = json!({"id":"large", "method":"attachment.stage", "params":{
        "message_id":"large", "name":"large.png", "data_base64": encoded
    }})
    .to_string();
    assert!(body.len() > MAX_BODY_BYTES);
    let mut headers = h.cookie_headers();
    headers.push(("X-Mercury-IDE", "1".into()));
    assert_eq!(h.rpc(&headers, &body).0, 200);
    assert_eq!(h.backend.calls.lock().unwrap().len(), 1);
    let ordinary = json!({"id":"large", "method":"agent.prompt", "params":{"text":"x".repeat(MAX_BODY_BYTES)}}).to_string();
    assert_eq!(h.rpc(&headers, &ordinary).0, 413);
    let head = format!("POST /api/rpc HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nContent-Length: {}\r\n\r\n", h.host(), h.server.token(), super::MAX_ATTACHMENT_BODY_BYTES + 1);
    assert_eq!(h.raw(head.as_bytes()).0, 413);
    assert_eq!(h.backend.calls.lock().unwrap().len(), 1);
}

#[test]
fn chunked_transfer_encoding_is_refused() {
    let h = Harness::new();
    let req = format!(
        "POST /api/rpc HTTP/1.1\r\nHost: {}\r\nAuthorization: Bearer {}\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
        h.host(),
        h.server.token()
    );
    let (status, _, _) = h.raw(req.as_bytes());
    assert!(status == 400 || status == 501, "status {status}");
}

#[test]
fn oversized_headers_are_refused() {
    let h = Harness::new();
    let req = format!(
        "GET / HTTP/1.1\r\nHost: {}\r\nX-Pad: {}\r\n\r\n",
        h.host(),
        "a".repeat(64 * 1024)
    );
    let (status, _, _) = h.raw(req.as_bytes());
    assert_eq!(status, 431);
}

#[test]
fn bind_outside_loopback_is_refused() {
    for addr in ["0.0.0.0:0", "192.168.1.10:0", "[::]:0", "[::1]:0"] {
        let config = IdeConfig {
            bind: addr.parse().unwrap(),
        };
        let err = IdeServer::start(config, Arc::new(FakeBackend::default()))
            .err()
            .unwrap_or_else(|| panic!("{addr} must be refused"));
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput, "{addr}");
    }
}

#[test]
fn allowed_method_reaches_backend_and_response_returns() {
    let h = Harness::new();
    for method in [
        "session.snapshot",
        "usage.snapshot",
        "cron.list",
        "history.search",
        "knowledge.request",
        "learn.list",
        "route.preview",
        "agent.list",
    ] {
        let body = json!({"id": "42", "method": method, "params": {}}).to_string();
        let (status, head, resp) = h.rpc(&h.good_headers(), &body);
        assert_eq!(status, 200, "{method}");
        assert!(head.contains("application/json"));
        let value: Value = serde_json::from_str(&resp).unwrap();
        assert_eq!(value["id"], "42");
        assert_eq!(value["result"]["type"], "fake");
    }
    let calls = h.backend.calls.lock().unwrap();
    assert_eq!(calls.len(), 8);
    assert_eq!(calls[0]["method"], "session.snapshot");
}

#[test]
fn responses_have_no_cors_and_forbid_caching() {
    let h = Harness::new();
    let (status, head, _) = h.rpc(&h.good_headers(), SNAPSHOT);
    assert_eq!(status, 200);
    assert!(!head.contains("access-control-"), "{head}");
    assert!(head.contains("cache-control: no-store"));
    assert!(head.contains("x-content-type-options: nosniff"));
    assert!(head.contains("content-security-policy"));
}

#[test]
fn pages_and_api_without_token_are_401() {
    let h = Harness::new();
    let headers = vec![("Host", h.host())];
    for path in [
        "/",
        "/app.js",
        "/style.css",
        "/lib.js",
        "/i18n.js",
        "/favicon.ico",
        "/api/attention",
        "/api/events",
    ] {
        let (status, _, body) = h.request("GET", path, &headers, "");
        assert_eq!(status, 401, "{path}");
        assert!(!body.contains("<html"), "{path}");
    }
    assert_eq!(h.rpc(&headers, SNAPSHOT).0, 401);
    let bad = vec![("Host", "evil.example".to_string())];
    assert_eq!(h.request("GET", "/", &bad, "").0, 403);
}

#[test]
fn wrong_entry_token_is_401_and_sets_no_cookie() {
    let h = Harness::new();
    let headers = vec![("Host", h.host())];
    let (status, head, _) = h.request("GET", "/?t=nope", &headers, "");
    assert_eq!(status, 401);
    assert!(!head.contains("set-cookie"));
    let longer = format!("/?t={}x", h.server.token());
    assert_eq!(h.request("GET", &longer, &headers, "").0, 401);
}

#[test]
fn right_entry_token_redirects_with_httponly_strict_cookie_and_no_token_in_location() {
    let h = Harness::new();
    let headers = vec![("Host", h.host())];
    let path = format!("/?t={}", h.server.token());
    let (status, head, body) = h.request("GET", &path, &headers, "");
    assert_eq!(status, 302);
    let line = |name: &str| {
        head.lines()
            .find(|l| l.starts_with(name))
            .unwrap()
            .to_string()
    };
    assert_eq!(line("location:"), "location: /");
    let cookie = line("set-cookie:");
    assert!(cookie.contains("httponly"), "{cookie}");
    assert!(cookie.contains("samesite=strict"), "{cookie}");
    assert!(cookie.contains("path=/"), "{cookie}");
    assert!(
        !cookie.contains("max-age") && !cookie.contains("expires"),
        "{cookie}"
    );
    assert!(cookie.contains(&format!("mercury_ide={}", h.server.token().to_lowercase())));
    assert!(!head.contains("location: /?") && !body.contains(h.server.token()));
}

#[test]
fn cookie_serves_pages_and_get_api() {
    let h = Harness::new();
    let headers = h.cookie_headers();
    let (status, head, body) = h.request("GET", "/", &headers, "");
    assert_eq!(status, 200);
    assert!(head.contains("text/html"));
    assert!(body.contains("app.js"));
    let (status, head, body) = h.request("GET", "/app.js", &headers, "");
    assert_eq!(status, 200);
    assert!(head.contains("javascript"));
    assert!(body.contains("session.snapshot") || body.contains("api("));
    assert_eq!(h.request("GET", "/style.css", &headers, "").0, 200);
    let (status, head, body) = h.request("GET", "/i18n.js", &headers, "");
    assert_eq!(status, 200);
    assert!(head.contains("javascript"));
    assert!(body.contains("pt-BR") && body.contains("export function t("));
    assert_eq!(h.request("GET", "/api/events", &headers, "").0, 200);
    let wrong = vec![
        ("Host", h.host()),
        ("Cookie", "mercury_ide=nope".to_string()),
    ];
    assert_eq!(h.request("GET", "/", &wrong, "").0, 401);
}

#[test]
fn cookie_alone_cannot_post_rpc_but_with_custom_header_or_bearer_can() {
    let h = Harness::new();
    let mut headers = h.cookie_headers();
    headers.push(("Origin", h.origin()));
    let (status, _, _) = h.rpc(&headers, SNAPSHOT);
    assert_eq!(status, 403);
    assert!(h.backend.calls.lock().unwrap().is_empty());

    headers.push(("X-Mercury-IDE", "0".to_string()));
    assert_eq!(h.rpc(&headers, SNAPSHOT).0, 403);
    headers.pop();
    headers.push(("X-Mercury-IDE", "1".to_string()));
    assert_eq!(h.rpc(&headers, SNAPSHOT).0, 200);

    let mut bearer = h.good_headers();
    bearer.push(("Cookie", "mercury_ide=nope".to_string()));
    assert_eq!(h.rpc(&bearer, SNAPSHOT).0, 200);
}

#[test]
fn cookie_with_wrong_origin_or_host_is_403() {
    let h = Harness::new();
    let mut headers = h.cookie_headers();
    headers.push(("X-Mercury-IDE", "1".to_string()));
    headers.push(("Origin", "http://evil.example".to_string()));
    assert_eq!(h.rpc(&headers, SNAPSHOT).0, 403);
    let mut headers = h.cookie_headers();
    headers[0] = ("Host", "evil.example".to_string());
    assert_eq!(h.request("GET", "/", &headers, "").0, 403);
}

#[test]
fn printed_url_carries_token_in_query_not_fragment() {
    let h = Harness::new();
    assert_eq!(
        h.server.url(),
        format!("http://{}/?t={}", h.addr(), h.server.token())
    );
}

#[test]
fn identity_page_keeps_csp_shows_three_states_and_loads_nothing_external() {
    let h = Harness::new();
    let headers = h.cookie_headers();
    let mut assets = Vec::new();
    for path in ["/", "/app.js", "/style.css", "/lib.js", "/i18n.js"] {
        let (status, head, body) = h.request("GET", path, &headers, "");
        assert_eq!(status, 200, "{path}");
        assert!(
            head.contains("content-security-policy: default-src 'self'; frame-ancestors 'none'"),
            "{path}: {head}"
        );
        assert!(
            !body.contains("http://") && !body.contains("https://"),
            "{path}"
        );
        assets.push(body);
    }
    let (favicon_status, _, favicon_body) = h.request("GET", "/favicon.ico", &headers, "");
    assert_eq!(favicon_status, 204);
    assert!(favicon_body.is_empty());
    let (_, lib_head, _) = h.request("GET", "/lib.js", &headers, "");
    assert!(lib_head.contains("javascript"));
    let (_, css_head, _) = h.request("GET", "/style.css", &headers, "");
    assert!(css_head.contains("text/css"), "{css_head}");
    // Sem script ou estilo inline, que a CSP bloquearia.
    let html = &assets[0];
    assert!(!html.contains("style=") && !html.contains(" onclick="));
    assert!(html.contains(r#"<script type="module" src="/app.js"></script>"#));
    // Textos vêm de i18n.js (inglês padrão, PT-BR opcional); o HTML só traz chaves.
    assert!(html.contains(r#"<html lang="en""#));
    assert!(html.contains(r#"data-i18n="btn.copy""#));
    assert!(html.contains(r#"id="langEn""#) && html.contains(r#"id="langPt""#));
    let i18n = &assets[4];
    assert!(i18n.contains("Copy draft") && i18n.contains("Copiar rascunho"));
    assert!(i18n.contains("dictation is available in the TUI (prefix+shift+v) in this version"));
    assert!(i18n.contains("ditado disponível na TUI (prefix+shift+v) nesta versão"));
    assert!(!i18n.contains("navigator.language"));
    assert!(html.contains(r#"id="dictate" aria-disabled="true""#));
    assert!(html.contains(r#"href="/style.css""#));
    // Único script externo (módulo), sem inline; i18n.js entra por import.
    assert_eq!(html.matches("<script").count(), 1);
    assert!(assets[1].contains("from './i18n.js'") && assets[3].contains("from \"./i18n.js\""));
    // Rótulos de estado: forma + palavra.
    let js = &assets[3];
    assert!(assets[1].contains("credentials: 'same-origin'"));
    assert!(assets[1].contains("X-Mercury-IDE"));
    assert!(assets[1].contains("attachment.stage"));
    assert!(assets[1].contains("agent.prompt"));
    for key in ["needs_you", "finished_unseen", "working"] {
        assert!(js.contains(key), "{key}");
    }
    for label in [
        "precisa de você",
        "trabalhando sozinho",
        "terminou e não visto",
        "needs you",
        "working on its own",
        "finished, not seen",
    ] {
        assert!(i18n.contains(label), "{label}");
    }
    for glyph in ["×", "◐", "✓"] {
        assert!(js.contains(glyph), "{glyph}");
    }
    // Tema escuro por padrão, claro disponível.
    assert!(html.contains(r#"data-theme="dark""#));
    assert!(assets[2].contains("--bg:#0C161F") && assets[2].contains("--bg:#F6F8F7"));
    assert!(assets[2].contains("IBM Plex Mono"));
    assert!(!assets[2].contains("@font-face") && !assets[2].contains("@import"));
}

#[test]
fn events_require_token_and_stream_backend_lines_as_sse() {
    let h = Harness::new();
    let path = "/api/events";
    let no_token = vec![("Host", h.host())];
    assert_eq!(h.request("GET", path, &no_token, "").0, 401);

    let (status, head, body) = h.request("GET", path, &h.good_headers(), "");
    assert_eq!(status, 200);
    assert!(head.contains("text/event-stream"));
    assert!(body.contains(r#"data: {"result":{"type":"subscription_started"}}"#));
    assert!(body.contains(r#"data: {"event":"workspace_renamed"}"#));
}

#[test]
fn token_is_random_per_session_and_not_logged_by_debug() {
    let a = Harness::new();
    let b = Harness::new();
    assert_eq!(a.server.token().len(), 43);
    assert_ne!(a.server.token(), b.server.token());
    assert!(!format!("{:?}", a.server).contains(a.server.token()));
}

struct SnapshotBackend;

impl Backend for SnapshotBackend {
    fn call(&self, request: Value) -> std::io::Result<Value> {
        // Servidor antigo: não conhece `attention.get`.
        if request["method"] == "attention.get" {
            return Ok(
                json!({"id": request["id"], "error": {"code": "invalid_request", "message": "unknown method"}}),
            );
        }
        assert_eq!(request["method"], "session.snapshot");
        let agent = |pane: &str, status: &str| {
            json!({
                "terminal_id": format!("t-{pane}"), "agent_status": status,
                "workspace_id": "w1", "tab_id": "w1:1", "pane_id": pane,
                "focused": false, "revision": 1, "name": format!("agent-{pane}"),
            })
        };
        Ok(
            json!({"id": request["id"], "result": {"type": "session_snapshot", "snapshot": {
                "version": "0", "protocol": 1, "workspaces": [], "tabs": [], "panes": [],
                "layouts": [],
                "agents": [agent("p1", "working"), agent("p2", "blocked")],
            }}}),
        )
    }

    fn subscribe(&self, _: Value) -> std::io::Result<EventLines> {
        Ok(Box::new(std::iter::empty()))
    }
}

#[test]
fn attention_route_reuses_the_shared_attention_reducer() {
    let server = IdeServer::start(IdeConfig::loopback(0), Arc::new(SnapshotBackend)).unwrap();
    let h = Harness {
        server,
        backend: Arc::new(FakeBackend::default()),
    };
    let no_token = vec![("Host", h.host())];
    assert_eq!(h.request("GET", "/api/attention", &no_token, "").0, 401);
    let (status, _, body) = h.request("GET", "/api/attention", &h.good_headers(), "");
    assert_eq!(status, 200);
    let entries: Vec<Value> = serde_json::from_str(&body).unwrap();
    assert_eq!(entries.len(), 2);
    // Most urgent first: blocked ("precisa de você") before working.
    assert_eq!(entries[0]["attention"], "needs_you");
    assert_eq!(entries[0]["pane_id"], "p2");
    assert_eq!(entries[1]["attention"], "working");
}

struct AttentionBackend(Mutex<Vec<String>>);

impl Backend for AttentionBackend {
    fn call(&self, request: Value) -> std::io::Result<Value> {
        let method = request["method"].as_str().unwrap().to_string();
        self.0.lock().unwrap().push(method.clone());
        assert_eq!(method, "attention.get");
        Ok(
            json!({"id": request["id"], "result": {"type": "attention_list", "entries": [{
                "attention": "finished_unseen", "pane_id": "p1", "terminal_id": "t1",
                "workspace_id": "w1", "tab_id": "w1:1", "completion_seq": 3,
            }]}}),
        )
    }

    fn subscribe(&self, _: Value) -> std::io::Result<EventLines> {
        Ok(Box::new(std::iter::empty()))
    }
}

#[test]
fn attention_route_uses_the_server_seen_store_when_available() {
    let backend = Arc::new(AttentionBackend(Mutex::default()));
    let server = IdeServer::start(IdeConfig::loopback(0), backend.clone()).unwrap();
    let h = Harness {
        server,
        backend: Arc::new(FakeBackend::default()),
    };
    let (status, _, body) = h.request("GET", "/api/attention", &h.good_headers(), "");
    assert_eq!(status, 200);
    let entries: Vec<Value> = serde_json::from_str(&body).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["attention"], "finished_unseen");
    assert_eq!(*backend.0.lock().unwrap(), ["attention.get"]);
}

#[test]
fn attention_methods_are_in_the_allowlist() {
    let h = Harness::new();
    for method in ["attention.get", "attention.mark_seen"] {
        let body = json!({"id": "1", "method": method, "params": {"all": true}}).to_string();
        let (status, _, _) = h.rpc(&h.good_headers(), &body);
        assert_eq!(status, 200, "{method}");
    }
    let calls = h.backend.calls.lock().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1]["method"], "attention.mark_seen");
}

#[test]
fn backend_failure_is_502_without_leaking_details() {
    struct Down;
    impl Backend for Down {
        fn call(&self, _: Value) -> std::io::Result<Value> {
            Err(std::io::Error::other("secret socket path /tmp/x"))
        }
        fn subscribe(&self, _: Value) -> std::io::Result<EventLines> {
            Err(std::io::Error::other("secret"))
        }
    }
    let server = IdeServer::start(IdeConfig::loopback(0), Arc::new(Down)).unwrap();
    let h = Harness {
        server,
        backend: Arc::new(FakeBackend::default()),
    };
    let (status, _, body) = h.rpc(&h.good_headers(), SNAPSHOT);
    assert_eq!(status, 502);
    assert!(!body.contains("secret"));
}
