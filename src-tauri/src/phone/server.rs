//! The page's server: who may ask, and what each path answers.
//!
//! Once the person allows it, the server listens on every network, so anyone
//! near can ask, and can write any header. A header can refuse a request and
//! never admits one. Only a paired phone's cookie admits.
//!
//! Most phones ask over plain HTTP, which their own network can read. Tailscale
//! encrypts what it carries, and an address of the person's own can be HTTPS.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use quota_core::clock::Clock;
use quota_core::ports::{PhonePageConfig, PhonePageRepository, RepositoryError, StoredPhone};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::sync::{Mutex, Semaphore, watch};
use tokio::task::JoinSet;

use super::addresses::Tailnet;
use super::pairing::{Pairing, hash, new_key};
use super::settings::{is_own, is_tailscale_name, name_of};
use super::{MAX_PHONES, PhonePageSource, http};
use http::{Rejection, Request, Response};

/// How many connections are answered at once; the next waits its turn.
const MAX_CONNECTIONS: usize = 16;
/// How many more may wait for that turn.
const BACKLOG: u32 = 1024;
/// The page is on this computer, so only a wrong address takes this long.
const ANSWER_LIMIT: Duration = Duration::from_secs(3);
const ANSWER_BYTES: u64 = 4096;
/// The `__Host-` prefix makes a browser refuse the cookie unless it is Secure,
/// for the whole site, and set by this exact host.
const SECURE_COOKIE: &str = "__Host-quota_phone";
/// The key's name on plain HTTP, where a browser drops a Secure cookie.
const PLAIN_COOKIE: &str = "quota_phone";
/// Browsers cap a cookie's life at 400 days. Each day's use renews it.
const COOKIE_SECONDS: u32 = 400 * 24 * 60 * 60;
/// A visit is recorded, and the cookie renewed, at most this often.
const SEEN_EVERY_MINUTES: i64 = 5;
/// The header Tailscale Serve, which runs on this computer, adds for a
/// signed-in visitor.
const TAILSCALE_LOGIN: &str = "tailscale-user-login";

const UNKNOWN_HOST: &str = "Quota does not answer at this address. Scan the QR code in Quota on your computer, under Settings, Phone.";
const OTHER_LOGIN: &str = "Quota shows this page to another Tailscale sign-in.";

const JSON: &str = "application/json";
/// The code of a refusal that only a paired phone's cookie would end.
const UNPAIRED: &str = "unpaired";

/// What one running server answers from.
pub(super) struct Site {
    pub(super) config: PhonePageConfig,
    pub(super) repository: Arc<dyn PhonePageRepository>,
    pub(super) source: Arc<dyn PhonePageSource>,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) pairing: Arc<Mutex<Pairing>>,
    pub(super) tailnet: Arc<Tailnet>,
}

/// The two ends of one connection.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ends {
    pub(super) visitor: IpAddr,
    /// The address of this computer the visitor connected to.
    pub(super) here: IpAddr,
}

/// Whether no program has `port` on any network. It accepts nobody meanwhile.
///
/// A page opened here first can move to every network later, and nothing would
/// say before then that another program answers there.
pub(super) fn is_unused(port: u16) -> bool {
    bound(Ipv4Addr::UNSPECIFIED, port).is_ok()
}

/// Opens the listener, on this computer alone or on every network it is on.
pub(super) fn listen(port: u16, every_network: bool) -> std::io::Result<TcpListener> {
    let at = if every_network {
        Ipv4Addr::UNSPECIFIED
    } else {
        Ipv4Addr::LOCALHOST
    };
    bound(at, port)?.listen(BACKLOG)
}

fn bound(at: Ipv4Addr, port: u16) -> std::io::Result<TcpSocket> {
    let socket = TcpSocket::new_v4()?;
    // Without this, Windows opens every network while another program already
    // has the port on one of them, and that program keeps its visitors.
    #[cfg(windows)]
    socket2::SockRef::from(&socket).set_exclusive_address(true)?;
    // Elsewhere a port the page has just left would seem taken without this.
    // On Windows the same option would share a port that is in use.
    #[cfg(not(windows))]
    socket.set_reuseaddr(true)?;
    socket.bind((at, port).into())?;
    Ok(socket)
}

/// Whether this page answers at `at`, a number with its port, when it is asked
/// for `authority`. Nobody is paired in the asking, so its answer is a refusal.
pub(super) async fn answers(at: &str, authority: &str) -> bool {
    let asked = async {
        let mut stream = TcpStream::connect(at).await?;
        let request = format!("GET /api/snapshot HTTP/1.1\r\nHost: {authority}\r\n\r\n");
        stream.write_all(request.as_bytes()).await?;
        let mut answer = String::new();
        stream
            .take(ANSWER_BYTES)
            .read_to_string(&mut answer)
            .await?;
        Ok::<_, std::io::Error>(answer)
    };
    tokio::time::timeout(ANSWER_LIMIT, asked)
        .await
        .is_ok_and(|answer| {
            answer.is_ok_and(|answer| {
                answer.starts_with("HTTP/1.1 401 ")
                    && answer.contains(&format!("\r\n{}: 1\r\n", http::MARKER))
                    && answer.contains(UNPAIRED)
            })
        })
}

/// Answers connections from the latest `site` until its sender is dropped, and
/// has ended them all by then: Windows documents that one still open can keep
/// the port from being opened again.
pub(super) async fn serve(listener: TcpListener, site: watch::Receiver<Arc<Site>>) {
    let mut connections = JoinSet::new();
    let mut stopped = site.clone();
    tokio::select! {
        () = accept(&listener, &site, &mut connections) => {}
        _ = stopped.wait_for(|_| false) => {}
    }
    drop(listener);
    connections.shutdown().await;
}

async fn accept(
    listener: &TcpListener,
    site: &watch::Receiver<Arc<Site>>,
    connections: &mut JoinSet<()>,
) {
    let permits = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        let Ok(permit) = permits.clone().acquire_owned().await else {
            return;
        };
        while connections.try_join_next().is_some() {}
        match listener.accept().await {
            Ok((stream, visitor)) => {
                let Ok(here) = stream.local_addr() else {
                    continue;
                };
                let ends = Ends {
                    visitor: visitor.ip(),
                    here: here.ip(),
                };
                let site = site.clone();
                connections.spawn(async move {
                    answer_connection(stream, ends, &site).await;
                    drop(permit);
                });
            }
            // Out of file handles, most likely. A short rest keeps the loop
            // from spinning until some are free.
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
}

async fn answer_connection(mut stream: TcpStream, ends: Ends, site: &watch::Receiver<Arc<Site>>) {
    let response = match http::read_request(&mut stream).await {
        Ok(request) => {
            // Copied out: a change of the settings waits for a borrowed one.
            let site = site.borrow().clone();
            site.answer(&request, ends).await
        }
        Err(Rejection::Status(status)) => Response::refusal(status, "bad_request"),
        Err(Rejection::Gone) => return,
    };
    if http::write_response(&mut stream, &response).await.is_ok() {
        drain(&mut stream).await;
    }
}

/// Reads what the client still had to say, briefly. Closing with bytes unread
/// makes the system reset the connection, which can lose the answer.
async fn drain(stream: &mut TcpStream) {
    let discard = async {
        let mut chunk = [0_u8; 1024];
        for _ in 0..64 {
            if !matches!(stream.read(&mut chunk).await, Ok(count) if count > 0) {
                return;
            }
        }
    };
    if tokio::time::timeout(Duration::from_secs(1), discard)
        .await
        .is_err()
    {
        tracing::debug!("a phone page visitor kept its connection open");
    }
}

impl Site {
    pub(super) async fn answer(&self, request: &Request, ends: Ends) -> Response {
        if let Some(refusal) = self.refuse_visitor(request, ends).await {
            return refusal;
        }
        match (request.method.as_str(), request.path.as_str()) {
            ("GET", "/api/snapshot") => self.snapshot(request).await,
            ("POST", "/api/pair") => self.pair(request).await,
            ("GET", path) => self.file(path),
            (_, "/api/snapshot" | "/api/pair") => Response::refusal(405, "method_not_allowed"),
            _ => Response::refusal(405, "read_only"),
        }
    }

    /// The checks every request passes first, the page's own files included.
    async fn refuse_visitor(&self, request: &Request, ends: Ends) -> Option<Response> {
        if !is_private(ends.here) {
            return Some(refuse(request, 421, "unknown_host", UNKNOWN_HOST));
        }
        let host = request.sole_header("host").and_then(name_of);
        let known_host = match host {
            Some(name) => self.is_called(name, ends.here).await,
            None => false,
        };
        if !known_host {
            return Some(refuse(request, 421, "unknown_host", UNKNOWN_HOST));
        }
        let expected = self.config.tailscale_login.as_deref()?;
        // From anywhere else, the visitor wrote the header themselves.
        let expected_visitor = ends.visitor.is_loopback()
            && request
                .sole_header(TAILSCALE_LOGIN)
                .is_some_and(|login| login.eq_ignore_ascii_case(expected));
        (!expected_visitor).then(|| refuse(request, 403, "other_login", OTHER_LOGIN))
    }

    /// Whether `name` is an address of this page: one the person typed or, once
    /// every network may ask, this computer's own.
    ///
    /// This stops a web page that points its own name at this computer from
    /// asking for the page through the visitor's browser.
    async fn is_called(&self, name: &str, here: IpAddr) -> bool {
        if is_own(&self.config, name) {
            return true;
        }
        if !self.config.every_network {
            return false;
        }
        if let Ok(number) = name.parse::<Ipv4Addr>() {
            return here == number;
        }
        let name = name.to_ascii_lowercase();
        is_tailscale_name(&name) && self.tailnet.is_named(&name).await
    }

    fn file(&self, path: &str) -> Response {
        let (file, content_type) = match path {
            "/" => ("index.html", "text/html; charset=utf-8"),
            "/app.js" => ("app.js", "text/javascript; charset=utf-8"),
            "/app.css" => ("app.css", "text/css; charset=utf-8"),
            "/sw.js" => ("sw.js", "text/javascript; charset=utf-8"),
            "/icon.png" => ("icon.png", "image/png"),
            "/manifest.webmanifest" => ("manifest.webmanifest", "application/manifest+json"),
            "/icon-192.png" => ("icon-192.png", "image/png"),
            "/icon-512.png" => ("icon-512.png", "image/png"),
            "/icon-maskable.png" => ("icon-maskable.png", "image/png"),
            _ => return Response::refusal(404, "not_found"),
        };
        self.source.file(file).map_or_else(
            || Response::refusal(404, "not_found"),
            |bytes| Response::new(200, content_type, bytes),
        )
    }

    async fn snapshot(&self, request: &Request) -> Response {
        let sent = [SECURE_COOKIE, PLAIN_COOKIE]
            .into_iter()
            .find_map(|name| Some((name, request.sole_cookie(name)?)));
        let Some((name, key)) = sent else {
            return Response::refusal(401, UNPAIRED);
        };
        let phone = match self.repository.phone_by_hash(&hash(key)).await {
            Ok(Some(phone)) => phone,
            Ok(None) => return Response::refusal(401, UNPAIRED),
            Err(error) => return unavailable(&error),
        };
        let Ok(body) = serde_json::to_vec(&self.source.page().await) else {
            return Response::refusal(500, "unavailable");
        };
        let response = Response::new(200, JSON, body);
        let now = self.clock.now();
        if now - phone.last_seen_at < chrono::Duration::minutes(SEEN_EVERY_MINUTES) {
            return response;
        }
        if let Err(error) = self.repository.mark_seen(&phone.id, now).await {
            tracing::warn!(owner = %error.owner, "a phone's visit could not be recorded");
        }
        response.with_cookie(cookie(name, key))
    }

    async fn pair(&self, request: &Request) -> Response {
        let Some(cookie_name) = self.sent_by_the_page(request) else {
            return Response::refusal(403, "other_origin");
        };
        let Some(code) = typed_code(&request.body) else {
            return Response::refusal(400, "bad_request");
        };
        let now = self.clock.now();
        if !self.pairing.lock().await.redeem(&code, now) {
            return Response::refusal(403, "code_refused");
        }
        match self.add_phone(request, now).await {
            Ok(Some(key)) => Response::new(200, JSON, br#"{"paired":true}"#.to_vec())
                .with_cookie(cookie(cookie_name, &key)),
            Ok(None) => Response::refusal(500, "unavailable"),
            Err(error) => unavailable(&error),
        }
    }

    /// Stores the phone and returns its key, or `None` when none can be made.
    async fn add_phone(
        &self,
        request: &Request,
        now: DateTime<Utc>,
    ) -> Result<Option<String>, RepositoryError> {
        let Ok(key) = new_key() else {
            return Ok(None);
        };
        if self.repository.phones().await?.len() >= MAX_PHONES {
            return Ok(None);
        }
        let phone = StoredPhone {
            id: uuid::Uuid::new_v4().to_string(),
            label: phone_kind(request.sole_header("user-agent")).to_owned(),
            paired_at: now,
            last_seen_at: now,
        };
        self.repository.add_phone(&phone, &hash(&key)).await?;
        Ok(Some(key))
    }

    /// The cookie to answer a code with, or `None` when this page's own script
    /// did not send it: another site cannot send this content type without
    /// being asked first, nor forge its origin.
    fn sent_by_the_page(&self, request: &Request) -> Option<&'static str> {
        if request.sole_header("content-type") != Some(JSON) {
            return None;
        }
        let (scheme, authority) = request.sole_header("origin")?.split_once("://")?;
        // Nothing stands between a plain address and this server, so the page's
        // origin is the very host it asked. A proxy may have changed the host.
        let direct = request
            .sole_header("host")
            .is_some_and(|host| host.eq_ignore_ascii_case(authority));
        match scheme {
            // Only a proxy of the person's own makes this page HTTPS.
            "https" if name_of(authority).is_some_and(|name| is_own(&self.config, name)) => {
                Some(SECURE_COOKIE)
            }
            "http" if direct => Some(PLAIN_COOKIE),
            _ => None,
        }
    }
}

/// Whether an address of this computer is on a private network, on Tailscale or
/// on this computer alone. The listener has every address the computer has, and
/// one of those can be public.
fn is_private(here: IpAddr) -> bool {
    match here {
        IpAddr::V4(here) => {
            // 100.64.0.0/10, which Tailscale takes its addresses from.
            let shared = here.octets()[0] == 100 && here.octets()[1] & 0b1100_0000 == 64;
            here.is_private() || here.is_loopback() || shared
        }
        IpAddr::V6(_) => false,
    }
}

/// Refuses with a code the page reads, or with a sentence when a person's
/// browser asked for the page itself.
fn refuse(request: &Request, status: u16, code: &'static str, sentence: &str) -> Response {
    if request.path.starts_with("/api/") {
        Response::refusal(status, code)
    } else {
        Response::new(
            status,
            "text/plain; charset=utf-8",
            sentence.as_bytes().to_vec(),
        )
    }
}

fn unavailable(error: &RepositoryError) -> Response {
    tracing::warn!(owner = %error.owner, "the paired phones could not be read or saved");
    Response::refusal(500, "unavailable")
}

fn cookie(name: &str, key: &str) -> String {
    let secure = if name == SECURE_COOKIE {
        "; Secure"
    } else {
        ""
    };
    format!("{name}={key}; Path=/; Max-Age={COOKIE_SECONDS}; HttpOnly; SameSite=Strict{secure}")
}

fn typed_code(body: &[u8]) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Typed {
        code: String,
    }
    serde_json::from_slice::<Typed>(body)
        .ok()
        .map(|typed| typed.code)
}

/// What the list of phones calls it. The browser's full description names a
/// model and version nobody asked for, so only the kind is kept.
fn phone_kind(user_agent: Option<&str>) -> &'static str {
    let user_agent = user_agent.unwrap_or_default();
    [
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android phone"),
    ]
    .into_iter()
    .find_map(|(mark, kind)| user_agent.contains(mark).then_some(kind))
    .unwrap_or("Browser")
}
