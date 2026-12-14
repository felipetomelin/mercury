//! HTTP/1.1 mínimo: uma requisição por conexão, sem keep-alive, sem chunked.

use std::io::{self, Read, Write};
use std::net::TcpStream;

use serde_json::Value;

pub struct Request {
    pub method: String,
    target: String,
    headers: Vec<(String, String)>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    /// Valor cru de um parâmetro da query (sem decodificação: o token é base64 URL-safe).
    pub fn query_param(&self, name: &str) -> Option<&str> {
        let (_, query) = self.target.split_once('?')?;
        query
            .split('&')
            .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
    }

    /// Valor de um cookie pelo nome.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.header("cookie")?
            .split(';')
            .find_map(|pair| pair.trim().strip_prefix(name)?.strip_prefix('='))
    }
}

pub struct Head {
    pub request: Request,
    /// Bytes do corpo que vieram junto com o cabeçalho.
    pub leftover: Vec<u8>,
}

pub struct Response {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
    extra_headers: Vec<String>,
}

impl Response {
    pub fn text(status: u16, message: &str) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8",
            body: message.as_bytes().to_vec(),
            extra_headers: Vec::new(),
        }
    }

    pub fn html(body: &str) -> Self {
        Self {
            status: 200,
            content_type: "text/html; charset=utf-8",
            body: body.as_bytes().to_vec(),
            extra_headers: Vec::new(),
        }
    }

    pub fn javascript(body: &str) -> Self {
        Self {
            status: 200,
            content_type: "text/javascript; charset=utf-8",
            body: body.as_bytes().to_vec(),
            extra_headers: Vec::new(),
        }
    }

    pub fn css(body: &str) -> Self {
        Self {
            status: 200,
            content_type: "text/css; charset=utf-8",
            body: body.as_bytes().to_vec(),
            extra_headers: Vec::new(),
        }
    }

    pub fn json(status: u16, value: &Value) -> Self {
        Self {
            status,
            content_type: "application/json",
            body: value.to_string().into_bytes(),
            extra_headers: Vec::new(),
        }
    }

    /// Resposta já enviada (ou impossível de enviar): `write_response` não escreve nada.
    pub fn none() -> Self {
        Self {
            status: 0,
            content_type: "",
            body: Vec::new(),
            extra_headers: Vec::new(),
        }
    }

    /// 302 para `location` definindo um cookie de sessão HttpOnly e SameSite=Strict.
    pub fn redirect_with_session_cookie(location: &str, name: &str, value: &str) -> Self {
        Self {
            status: 302,
            content_type: "text/plain; charset=utf-8",
            body: Vec::new(),
            extra_headers: vec![
                format!("Location: {location}"),
                format!("Set-Cookie: {name}={value}; Path=/; HttpOnly; SameSite=Strict"),
            ],
        }
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        302 => "Found",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        _ => "Error",
    }
}

/// Cabeçalhos fixos: sem CORS, sem cache, sem sniffing, sem embutir em frames.
const COMMON_HEADERS: &str = "Cache-Control: no-store\r\n\
X-Content-Type-Options: nosniff\r\n\
Referrer-Policy: no-referrer\r\n\
X-Frame-Options: DENY\r\n\
Content-Security-Policy: default-src 'self'; frame-ancestors 'none'\r\n\
Connection: close\r\n";

pub fn write_response(stream: &mut impl Write, response: &Response) -> io::Result<()> {
    if response.status == 0 {
        return Ok(());
    }
    let mut out = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{COMMON_HEADERS}",
        response.status,
        reason(response.status),
        response.content_type,
        response.body.len(),
    );
    for header in &response.extra_headers {
        out.push_str(header);
        out.push_str("\r\n");
    }
    out.push_str("\r\n");
    let mut out = out.into_bytes();
    out.extend_from_slice(&response.body);
    stream.write_all(&out)?;
    stream.flush()
}

pub fn write_sse_head(stream: &mut impl Write) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n{COMMON_HEADERS}\r\n"
    )?;
    stream.flush()
}

fn bad_request() -> Response {
    Response::text(400, "bad request")
}

pub fn read_head(stream: &mut TcpStream, max: usize) -> Result<Head, Response> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    let end = loop {
        if let Some(position) = buf.windows(4).position(|window| window == b"\r\n\r\n") {
            break position;
        }
        if buf.len() > max {
            return Err(Response::text(431, "headers too large"));
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return Err(bad_request()),
            Ok(count) => buf.extend_from_slice(&chunk[..count]),
        }
    };
    if end > max {
        return Err(Response::text(431, "headers too large"));
    }
    let leftover = buf[end + 4..].to_vec();
    let head = std::str::from_utf8(&buf[..end]).map_err(|_| bad_request())?;
    let mut lines = head.split("\r\n");

    let mut parts = lines.next().ok_or_else(bad_request)?.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(bad_request());
    };
    if !matches!(version, "HTTP/1.1" | "HTTP/1.0") || !target.starts_with('/') {
        return Err(bad_request());
    }

    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines {
        let (name, value) = line.split_once(':').ok_or_else(bad_request)?;
        if name.is_empty() || name.contains([' ', '\t']) {
            return Err(bad_request());
        }
        let name = name.to_ascii_lowercase();
        // Cabeçalhos que decidem segurança ou framing não podem se repetir.
        let unique = [
            "host",
            "origin",
            "authorization",
            "cookie",
            "content-length",
            "x-mercury-ide",
        ];
        if unique.contains(&name.as_str()) && headers.iter().any(|(key, _)| *key == name) {
            return Err(bad_request());
        }
        headers.push((name, value.trim().to_string()));
    }
    if headers.iter().any(|(name, _)| name == "transfer-encoding") {
        return Err(Response::text(501, "transfer-encoding not supported"));
    }
    Ok(Head {
        request: Request {
            method: method.to_string(),
            target: target.to_string(),
            headers,
        },
        leftover,
    })
}

pub fn read_body(
    stream: &mut TcpStream,
    request: &Request,
    leftover: Vec<u8>,
    max: usize,
) -> Result<Vec<u8>, Response> {
    let length = match request.header("content-length") {
        None => 0,
        Some(value) => value.parse::<usize>().map_err(|_| bad_request())?,
    };
    if length > max {
        return Err(Response::text(413, "payload too large"));
    }
    let mut body = leftover;
    if body.len() > length {
        return Err(bad_request());
    }
    let missing = (length - body.len()) as u64;
    stream
        .take(missing)
        .read_to_end(&mut body)
        .map_err(|_| bad_request())?;
    if body.len() != length {
        return Err(bad_request());
    }
    Ok(body)
}
