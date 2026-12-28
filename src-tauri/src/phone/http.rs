//! The small, strict part of HTTP/1.1 the phone page speaks.
//!
//! One request per connection, no transfer codings, and small fixed limits.
//! Anything a proxy and this parser could read differently, such as a repeated
//! `Host`, a folded header or a chunked body, is refused rather than guessed.

use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The longest request line and headers accepted, in bytes.
const MAX_HEAD: usize = 8 * 1024;
/// The longest body accepted, in bytes. The only body is a pairing code.
const MAX_BODY: usize = 1024;
/// How long a whole request may take to arrive.
const READ_DEADLINE: Duration = Duration::from_secs(5);
/// How long a response may take to leave.
const WRITE_DEADLINE: Duration = Duration::from_secs(15);

/// One accepted request.
#[derive(Debug)]
pub(super) struct Request {
    pub(super) method: String,
    /// The path alone; a query is dropped, because no route takes one.
    pub(super) path: String,
    headers: Vec<(String, String)>,
    pub(super) body: Vec<u8>,
}

impl Request {
    /// The header's value when it is present exactly once.
    ///
    /// A repeated header is reported as absent: whoever added the second one
    /// must not get to choose which value is believed.
    pub(super) fn sole_header(&self, name: &str) -> Option<&str> {
        let mut values = self.values(name);
        let first = values.next()?;
        values.next().is_none().then_some(first)
    }

    /// The named cookie's value when it is present exactly once.
    pub(super) fn sole_cookie(&self, name: &str) -> Option<&str> {
        let mut values = self
            .values("cookie")
            .flat_map(|header| header.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .filter_map(|(key, value)| (key == name).then_some(value));
        let first = values.next()?;
        values.next().is_none().then_some(first)
    }

    fn values<'r>(&'r self, name: &str) -> impl Iterator<Item = &'r str> {
        self.headers
            .iter()
            .filter(move |(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }
}

/// Why a request was not accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rejection {
    /// The connection closed or stalled; there is no one to answer.
    Gone,
    /// The request is answered with this status.
    Status(u16),
}

/// Reads one request.
pub(super) async fn read_request<S>(stream: &mut S) -> Result<Request, Rejection>
where
    S: AsyncRead + Unpin,
{
    tokio::time::timeout(READ_DEADLINE, read_whole(stream))
        .await
        .unwrap_or(Err(Rejection::Gone))
}

async fn read_whole<S>(stream: &mut S) -> Result<Request, Rejection>
where
    S: AsyncRead + Unpin,
{
    let mut received = Vec::with_capacity(1024);
    let head_end = loop {
        if let Some(end) = find(&received, b"\r\n\r\n") {
            break end;
        }
        if received.len() > MAX_HEAD {
            return Err(Rejection::Status(431));
        }
        read_more(stream, &mut received).await?;
    };
    let body_start = head_end + 4;
    let head = received.get(..head_end).unwrap_or_default();
    let mut request = parse_head(head)?;
    let length = body_length(&request)?;
    while received.len() < body_start + length {
        read_more(stream, &mut received).await?;
    }
    request.body = received
        .get(body_start..body_start + length)
        .unwrap_or_default()
        .to_vec();
    Ok(request)
}

async fn read_more<S>(stream: &mut S, received: &mut Vec<u8>) -> Result<(), Rejection>
where
    S: AsyncRead + Unpin,
{
    let mut chunk = [0_u8; 1024];
    match stream.read(&mut chunk).await {
        Ok(count) if count > 0 => {
            received.extend_from_slice(chunk.get(..count).unwrap_or_default());
            Ok(())
        }
        _ => Err(Rejection::Gone),
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn parse_head(head: &[u8]) -> Result<Request, Rejection> {
    const BAD: Rejection = Rejection::Status(400);
    // Printable ASCII only. A bare CR or LF, or any byte a proxy might treat
    // as a separator, therefore never survives inside a line.
    let text = std::str::from_utf8(head).map_err(|_| BAD)?;
    let mut lines = text.split("\r\n");
    let mut parts = lines.next().ok_or(BAD)?.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(BAD);
    };
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(Rejection::Status(505));
    }
    if !is_token(method) || !target.starts_with('/') || !printable(target) {
        return Err(BAD);
    }
    let mut headers = Vec::new();
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(BAD)?;
        if !is_token(name) || !value.bytes().all(|byte| byte == b'\t' || is_text(byte)) {
            return Err(BAD);
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
    }
    let path = target.split('?').next().unwrap_or(target);
    Ok(Request {
        method: method.to_owned(),
        path: path.to_owned(),
        headers,
        body: Vec::new(),
    })
}

fn body_length(request: &Request) -> Result<usize, Rejection> {
    if request.values("transfer-encoding").next().is_some() {
        return Err(Rejection::Status(400));
    }
    if request.values("content-length").next().is_none() {
        return Ok(0);
    }
    let length = request
        .sole_header("content-length")
        .filter(|value| !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()))
        .ok_or(Rejection::Status(400))?;
    match length.parse::<usize>() {
        Ok(length) if length <= MAX_BODY => Ok(length),
        _ => Err(Rejection::Status(413)),
    }
}

fn is_token(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&byte))
}

fn printable(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_graphic())
}

const fn is_text(byte: u8) -> bool {
    byte == b' ' || byte.is_ascii_graphic()
}

/// One response. Every one carries the same protective headers.
#[derive(Debug)]
pub(super) struct Response {
    status: u16,
    content_type: &'static str,
    set_cookie: Option<String>,
    body: Vec<u8>,
}

/// The header that tells the page an answer came from Quota itself, not from a
/// proxy in front of it. The page forgets what it kept only on such an answer.
pub(super) const MARKER: &str = "X-Quota-Phone";

/// Only this page's own files run, and nothing may frame it or send it on.
const CONTENT_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; \
     img-src 'self'; connect-src 'self'; worker-src 'self'; manifest-src 'self'; base-uri 'none'; \
     form-action 'none'; frame-ancestors 'none'";

impl Response {
    pub(super) const fn new(status: u16, content_type: &'static str, body: Vec<u8>) -> Self {
        Self {
            status,
            content_type,
            set_cookie: None,
            body,
        }
    }

    #[cfg(test)]
    pub(super) const fn status(&self) -> u16 {
        self.status
    }

    /// A JSON answer naming why a request was refused.
    pub(super) fn refusal(status: u16, reason: &'static str) -> Self {
        let body = serde_json::json!({ "error": reason }).to_string();
        Self::new(status, "application/json", body.into_bytes())
    }

    pub(super) fn with_cookie(mut self, cookie: String) -> Self {
        self.set_cookie = Some(cookie);
        self
    }

    fn head(&self) -> String {
        let status = self.status;
        let reason = reason_phrase(status);
        let content_type = self.content_type;
        let length = self.body.len();
        let cookie = self
            .set_cookie
            .as_ref()
            .map(|cookie| format!("Set-Cookie: {cookie}\r\n"))
            .unwrap_or_default();
        format!(
            "HTTP/1.1 {status} {reason}\r\n\
             Content-Type: {content_type}\r\n\
             Content-Length: {length}\r\n\
             Connection: close\r\n\
             Cache-Control: no-store\r\n\
             {MARKER}: 1\r\n\
             Content-Security-Policy: {CONTENT_POLICY}\r\n\
             X-Content-Type-Options: nosniff\r\n\
             X-Frame-Options: DENY\r\n\
             Referrer-Policy: no-referrer\r\n\
             Cross-Origin-Resource-Policy: same-origin\r\n\
             Cross-Origin-Opener-Policy: same-origin\r\n\
             {cookie}\r\n"
        )
    }
}

const fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Content Too Large",
        421 => "Misdirected Request",
        431 => "Request Header Fields Too Large",
        505 => "HTTP Version Not Supported",
        _ => "Internal Server Error",
    }
}

/// Sends a response and closes the connection's sending side.
pub(super) async fn write_response<S>(stream: &mut S, response: &Response) -> std::io::Result<()>
where
    S: AsyncWrite + Unpin,
{
    let send = async {
        stream.write_all(response.head().as_bytes()).await?;
        stream.write_all(&response.body).await?;
        stream.shutdown().await
    };
    tokio::time::timeout(WRITE_DEADLINE, send)
        .await
        .unwrap_or_else(|_| Err(std::io::ErrorKind::TimedOut.into()))
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
