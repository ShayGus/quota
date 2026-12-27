//! The loopback server: who may ask, and what each path answers.
//!
//! The server listens on `127.0.0.1` alone. Whatever carries a phone's request
//! to it, such as Tailscale Serve, runs on this computer. So does every other
//! program here, and any of them can write any header, so a header can refuse a
//! request and never admits one. Only a paired phone's cookie admits.

use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use quota_core::clock::Clock;
use quota_core::ports::{PhonePageConfig, PhonePageRepository, RepositoryError, StoredPhone};
use tokio::io::AsyncReadExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, Semaphore};
use tokio::task::JoinSet;

use super::pairing::{Pairing, hash, new_key};
use super::settings::{addresses, name_of};
use super::{MAX_PHONES, PhonePageSource, http};
use http::{Rejection, Request, Response};

/// How many connections are answered at once; the next waits its turn.
const MAX_CONNECTIONS: usize = 16;
/// The `__Host-` prefix makes a browser refuse the cookie unless it is Secure,
/// for the whole site, and set by this exact host.
const COOKIE: &str = "__Host-quota_phone";
/// Browsers cap a cookie's life at 400 days. Each day's use renews it.
const COOKIE_SECONDS: u32 = 400 * 24 * 60 * 60;
/// A visit is recorded, and the cookie renewed, at most this often.
const SEEN_EVERY_MINUTES: i64 = 5;
/// The header Tailscale Serve adds for a signed-in visitor.
const TAILSCALE_LOGIN: &str = "tailscale-user-login";

const UNKNOWN_HOST: &str = "Quota does not answer at this address. Add it in Quota on your computer, under Settings, Phone.";
const OTHER_LOGIN: &str = "Quota shows this page to another Tailscale sign-in.";

const JSON: &str = "application/json";

/// What one running server answers from.
pub(super) struct Site {
    pub(super) config: PhonePageConfig,
    pub(super) repository: Arc<dyn PhonePageRepository>,
    pub(super) source: Arc<dyn PhonePageSource>,
    pub(super) clock: Arc<dyn Clock>,
    pub(super) pairing: Arc<Mutex<Pairing>>,
}

/// Opens the listener. The address is a constant: no setting widens it.
pub(super) async fn listen(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await
}

/// Answers connections until the task is stopped. Stopping it stops every
/// answer in progress too, because the set owns them.
pub(super) async fn serve(listener: TcpListener, site: Arc<Site>) {
    let permits = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut connections = JoinSet::new();
    loop {
        let Ok(permit) = permits.clone().acquire_owned().await else {
            return;
        };
        while connections.try_join_next().is_some() {}
        match listener.accept().await {
            Ok((stream, _)) => {
                let site = site.clone();
                connections.spawn(async move {
                    answer_connection(stream, &site).await;
                    drop(permit);
                });
            }
            // Out of file handles, most likely. A short rest keeps the loop
            // from spinning until some are free.
            Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        }
    }
}

async fn answer_connection(mut stream: TcpStream, site: &Site) {
    let response = match http::read_request(&mut stream).await {
        Ok(request) => site.answer(&request).await,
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
    async fn answer(&self, request: &Request) -> Response {
        if let Some(refusal) = self.refuse_visitor(request) {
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
    fn refuse_visitor(&self, request: &Request) -> Option<Response> {
        let known_host = request
            .sole_header("host")
            .is_some_and(|host| self.allows_host(host));
        if !known_host {
            return Some(refuse(request, 421, "unknown_host", UNKNOWN_HOST));
        }
        let expected = self.config.tailscale_login.as_deref()?;
        let expected_visitor = request
            .sole_header(TAILSCALE_LOGIN)
            .is_some_and(|login| login.eq_ignore_ascii_case(expected));
        (!expected_visitor).then(|| refuse(request, 403, "other_login", OTHER_LOGIN))
    }

    /// Whether `authority`, a host with or without a port, is one Quota set up
    /// or the person typed. This is what stops a web page that points its own
    /// name at this computer from reading the page through the visitor's
    /// browser.
    fn allows_host(&self, authority: &str) -> bool {
        name_of(authority).is_some_and(|name| {
            addresses(&self.config)
                .into_iter()
                .filter_map(name_of)
                .any(|host| host.eq_ignore_ascii_case(name))
        })
    }

    fn file(&self, path: &str) -> Response {
        let (file, content_type) = match path {
            "/" => ("index.html", "text/html; charset=utf-8"),
            "/app.js" => ("app.js", "text/javascript; charset=utf-8"),
            "/app.css" => ("app.css", "text/css; charset=utf-8"),
            "/sw.js" => ("sw.js", "text/javascript; charset=utf-8"),
            "/icon.png" => ("icon.png", "image/png"),
            _ => return Response::refusal(404, "not_found"),
        };
        self.source.file(file).map_or_else(
            || Response::refusal(404, "not_found"),
            |bytes| Response::new(200, content_type, bytes),
        )
    }

    async fn snapshot(&self, request: &Request) -> Response {
        let Some(key) = request.sole_cookie(COOKIE) else {
            return Response::refusal(401, "unpaired");
        };
        let phone = match self.repository.phone_by_hash(&hash(key)).await {
            Ok(Some(phone)) => phone,
            Ok(None) => return Response::refusal(401, "unpaired"),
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
        response.with_cookie(cookie(key))
    }

    async fn pair(&self, request: &Request) -> Response {
        if !self.sent_by_the_page(request) {
            return Response::refusal(403, "other_origin");
        }
        let Some(code) = typed_code(&request.body) else {
            return Response::refusal(400, "bad_request");
        };
        let now = self.clock.now();
        if !self.pairing.lock().await.redeem(&code, now) {
            return Response::refusal(403, "code_refused");
        }
        match self.add_phone(request, now).await {
            Ok(Some(key)) => {
                Response::new(200, JSON, br#"{"paired":true}"#.to_vec()).with_cookie(cookie(&key))
            }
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

    /// Whether this page's own script sent the code: another site cannot send
    /// this content type without being asked first, nor forge its origin. A
    /// page on plain HTTP can be rewritten on its way, so only this computer's
    /// own may send one.
    fn sent_by_the_page(&self, request: &Request) -> bool {
        let own_origin = request
            .sole_header("origin")
            .and_then(|origin| origin.split_once("://"))
            .is_some_and(|(scheme, authority)| {
                let private = scheme == "https"
                    || (scheme == "http"
                        && matches!(name_of(authority), Some("localhost" | "127.0.0.1")));
                private && self.allows_host(authority)
            });
        own_origin && request.sole_header("content-type") == Some(JSON)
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

fn cookie(key: &str) -> String {
    format!("{COOKIE}={key}; Path=/; Max-Age={COOKIE_SECONDS}; HttpOnly; Secure; SameSite=Strict")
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
