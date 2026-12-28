//! The phone page's lock, driven over real connections.
//!
//! Intent: the page is off by default; a short one-time code pairs a phone; a removed phone is
//! refused; a header can refuse a request and never admits one, because any
//! visitor can write one.

use std::fmt::Write as _;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;

use jiff::{SignedDuration, Timestamp};
use quota_contracts::{CommandError, PhonePage, PhonePageSettings, PhonePageState};
use quota_core::clock::TestClock;
use quota_core::ports::PhonePageConfig;
use quota_domain::preferences::{AccountSort, IndicatorStyle};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::addresses::{Tailnet, Tailscale};
use super::{PhonePageService, PhonePageSource, server};

/// An address of the person's own, served over HTTPS by a proxy.
pub(super) const HOST: &str = "quota.example.com";
pub(super) const LOGIN: &str = "robin@example.test";

pub(super) struct EmptyOverview;

impl PhonePageSource for EmptyOverview {
    fn page(&self) -> Pin<Box<dyn Future<Output = PhonePage> + Send + '_>> {
        Box::pin(async {
            PhonePage {
                generated_at: start(),
                monitoring_paused: false,
                indicator_style: IndicatorStyle::Ring,
                account_sort: AccountSort::LeastRemaining,
                account_order: Vec::new(),
                accounts: Vec::new(),
                groups: Vec::new(),
                tokens: Vec::new(),
            }
        })
    }

    fn file(&self, name: &str) -> Option<Vec<u8>> {
        Some(name.as_bytes().to_vec())
    }
}

pub(super) fn start() -> Timestamp {
    "2026-12-01T12:00:00Z".parse().unwrap()
}

/// One phone page over its own database, on a port the system picked.
pub(super) struct Fixture {
    pub(super) service: PhonePageService,
    pub(super) clock: TestClock,
    pub(super) port: u16,
    pub(super) directory: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // The system clears its temporary folder; a leftover fails no test.
        drop(std::fs::remove_dir_all(&self.directory));
    }
}

impl Fixture {
    /// A page that was never set up, on a computer without Tailscale.
    pub(super) async fn stopped() -> Self {
        let directory = std::env::temp_dir().join(format!("quota-phone-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&directory).unwrap();
        let pool = quota_persistence::sqlite::open_pool(
            &directory.join("quota.sqlite"),
            quota_persistence::SqlitePoolSettings::default(),
        )
        .await
        .unwrap();
        quota_persistence::sqlite::run_migrations(&pool)
            .await
            .unwrap();
        let repository = quota_persistence::ports::SqlitePhonePageAdapter::new(
            quota_persistence::SqliteRepositories::new(pool),
        );
        let clock = TestClock::new(start());
        let service = PhonePageService {
            tailnet: Arc::new(Tailnet::new(Tailscale::At(directory.join("no-tailscale")))),
            ..PhonePageService::new(
                Arc::new(repository),
                Arc::new(EmptyOverview),
                Arc::new(clock.clone()),
            )
        };
        Self {
            service,
            clock,
            port: 0,
            directory,
        }
    }

    /// A page that answers on this computer alone, so that running these tests
    /// opens no port to the networks of whoever runs them.
    pub(super) async fn serving(tailscale_login: Option<&str>) -> Self {
        let mut fixture = Self::stopped().await;
        let listener = server::listen(0, false).unwrap();
        fixture.port = listener.local_addr().unwrap().port();
        let config = PhonePageConfig {
            enabled: true,
            port: fixture.port,
            host_names: vec![HOST.to_owned()],
            tailscale_login: tailscale_login.map(str::to_owned),
            every_network: false,
        };
        let mut running = fixture.service.running.lock().await;
        running.server = Some(fixture.service.start(listener, config.clone()));
        running.state = PhonePageState::Serving;
        running.config = config;
        drop(running);
        fixture
    }

    /// Sends `head` and `body` as they are, and returns the status and answer.
    pub(super) async fn send(&self, line: &str, headers: &[&str], body: &str) -> (u16, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        let mut request = format!("{line} HTTP/1.1\r\n");
        for header in headers {
            request.push_str(header);
            request.push_str("\r\n");
        }
        write!(request, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        let status = answer.split(' ').nth(1).unwrap().parse().unwrap();
        (status, answer)
    }

    async fn pair(&self, code: &str) -> (u16, String) {
        self.send(
            "POST /api/pair",
            &[
                &format!("Host: {HOST}"),
                &format!("Origin: https://{HOST}"),
                "Content-Type: application/json",
                "User-Agent: Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)",
            ],
            &format!(r#"{{"code":"{code}"}}"#),
        )
        .await
    }

    pub(super) async fn read(&self, cookie: &str) -> u16 {
        self.send(
            "GET /api/snapshot",
            &[&format!("Host: {HOST}"), &format!("Cookie: {cookie}")],
            "",
        )
        .await
        .0
    }

    /// The code Settings would show.
    pub(super) async fn code(&self) -> String {
        self.service.start_pairing().await.unwrap().code
    }

    /// Pairs a phone and returns the cookie its browser would send back.
    async fn paired(&self) -> String {
        let code = self.code().await;
        let (status, answer) = self.pair(&code).await;
        assert_eq!(status, 200, "{answer}");
        cookie_of(&answer).unwrap()
    }
}

pub(super) fn cookie_of(answer: &str) -> Option<String> {
    let line = answer
        .lines()
        .find_map(|line| line.strip_prefix("Set-Cookie: "))?;
    line.split(';').next().map(str::to_owned)
}

/// A code that is certainly not `code`.
fn wrong(code: &str) -> &'static str {
    if code == "00000000" {
        "11111111"
    } else {
        "00000000"
    }
}

#[tokio::test]
async fn the_page_is_off_until_it_is_turned_on_and_then_needs_nothing_else() {
    let fixture = Fixture::stopped().await;
    fixture.service.restore().await;
    let first = fixture.service.status().await.unwrap();
    assert!(!first.settings.enabled);
    assert_eq!(first.state, PhonePageState::Off);
    fixture.service.start_pairing().await.unwrap_err();

    let on = fixture
        .service
        .save(PhonePageSettings {
            enabled: true,
            ..first.settings
        })
        .await
        .unwrap();
    assert_eq!(on.state, PhonePageState::Serving);
    fixture.service.start_pairing().await.unwrap();
}

#[tokio::test]
async fn a_taken_port_is_reported_and_turning_the_page_off_closes_it() {
    let fixture = Fixture::serving(None).await;
    let taken = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut settings = fixture.service.status().await.unwrap().settings;

    settings.port = taken.local_addr().unwrap().port();
    let refused = fixture.service.save(settings.clone()).await;
    assert!(
        matches!(refused, Err(CommandError::ValidationFailed { ref reason, .. }) if reason.contains("Another program")),
        "{refused:?}"
    );
    // Paired phones still find the page where it was.
    let kept = fixture.service.status().await.unwrap();
    assert_eq!(kept.state, PhonePageState::Serving);
    assert_eq!(kept.settings.port, fixture.port);
    assert_eq!(fixture.read("").await, 401);

    drop(taken);
    let served = fixture.service.save(settings.clone()).await.unwrap();
    assert_eq!(served.state, PhonePageState::Serving);
    TcpStream::connect(("127.0.0.1", settings.port))
        .await
        .unwrap();

    settings.enabled = false;
    let off = fixture.service.save(settings.clone()).await.unwrap();
    assert_eq!(off.state, PhonePageState::Off);
    TcpStream::connect(("127.0.0.1", settings.port))
        .await
        .unwrap_err();
}

#[tokio::test]
async fn a_typed_address_keeps_what_a_browser_would_and_a_wrong_one_is_refused() {
    let fixture = Fixture::stopped().await;
    let mut settings = fixture.service.status().await.unwrap().settings;
    settings.host_names = vec![
        " https://Quota.Example.com:443/overview ".to_owned(),
        String::new(),
        HOST.to_owned(),
        "https://quota.example.com:8444/".to_owned(),
        "http://quota.example.com:443".to_owned(),
    ];
    let saved = fixture.service.save(settings.clone()).await.unwrap();
    assert_eq!(
        saved.settings.host_names,
        [
            HOST,
            "quota.example.com:8444",
            "http://quota.example.com:443"
        ]
    );

    for wrong in [
        "*",
        "my computer",
        "a..b",
        "-a.example",
        "https://",
        "ftp://quota.example.com",
        "https://quota.example.com:443@evil.example",
    ] {
        settings.host_names = vec![wrong.to_owned()];
        assert!(
            matches!(
                fixture.service.save(settings.clone()).await,
                Err(CommandError::ValidationFailed { ref field, .. }) if field == "host_names"
            ),
            "{wrong}"
        );
    }
}

/// From the request for a web app manifest: a browser takes one only with its own
/// type and when the page's policy names it, and it asks before the phone is paired.
#[tokio::test]
async fn the_manifest_and_its_icons_are_served_for_a_browser_to_install() {
    let fixture = Fixture::serving(None).await;
    let host = format!("Host: {HOST}");
    let (_, page) = fixture.send("GET /", &[&host], "").await;
    assert!(page.contains("manifest-src 'self'"), "{page}");
    for (path, file, kind) in [
        (
            "/manifest.webmanifest",
            "manifest.json",
            "application/manifest+json",
        ),
        ("/icon-192.png", "icon-192.png", "image/png"),
        ("/icon-512.png", "icon-512.png", "image/png"),
        ("/icon-maskable.png", "icon-maskable.png", "image/png"),
    ] {
        let (status, answer) = fixture.send(&format!("GET {path}"), &[&host], "").await;
        assert_eq!(status, 200, "{path}");
        assert!(
            answer.contains(&format!("Content-Type: {kind}\r\n")),
            "{answer}"
        );
        // The stand-in for the bundle answers with the name it was asked for.
        assert!(answer.ends_with(file), "{answer}");
    }
}

#[tokio::test]
async fn an_unpaired_visitor_is_refused_whatever_headers_it_forges() {
    let fixture = Fixture::serving(Some(LOGIN)).await;
    let host = format!("Host: {HOST}");
    let login = format!("Tailscale-User-Login: {LOGIN}");
    let made_up = format!("Cookie: __Host-quota_phone={}", "a".repeat(64));

    let headers = [host.as_str(), login.as_str(), "X-Forwarded-For: 127.0.0.1"];
    let (status, answer) = fixture.send("GET /api/snapshot", &headers, "").await;
    assert_eq!(status, 401, "{answer}");
    let headers = [host.as_str(), login.as_str(), made_up.as_str()];
    let (status, answer) = fixture.send("GET /api/snapshot", &headers, "").await;
    assert_eq!(status, 401, "{answer}");
}

#[tokio::test]
async fn a_right_code_pairs_one_phone_with_a_locked_down_cookie() {
    let fixture = Fixture::serving(None).await;
    let code = fixture.code().await;
    assert_eq!(code.len(), 8);

    let (status, answer) = fixture.pair(&code).await;
    assert_eq!(status, 200, "{answer}");
    let cookie_line = answer
        .lines()
        .find(|line| line.starts_with("Set-Cookie: __Host-quota_phone="))
        .unwrap();
    for attribute in ["; HttpOnly", "; Secure", "; SameSite=Strict", "; Path=/"] {
        assert!(cookie_line.contains(attribute), "{attribute}");
    }
    assert!(!cookie_line.contains("Domain"));
    assert_eq!(fixture.read(&cookie_of(&answer).unwrap()).await, 200);

    let status = fixture.service.status().await.unwrap();
    assert_eq!(status.phones.len(), 1);
    assert_eq!(status.phones.first().unwrap().label, "iPhone");
    assert_eq!(status.pairing_expires_at, None);
    assert_eq!(fixture.pair(&code).await.0, 403, "a code works once");
}

#[tokio::test]
async fn neither_the_code_nor_the_key_is_stored() {
    let fixture = Fixture::serving(None).await;
    let code = fixture.code().await;
    let (_, answer) = fixture.pair(&code).await;
    let cookie = cookie_of(&answer).unwrap();
    let (_, key) = cookie.split_once('=').unwrap();
    assert_eq!(fixture.read(&cookie).await, 200);

    let mut stored = String::new();
    for file in std::fs::read_dir(&fixture.directory).unwrap() {
        let bytes = std::fs::read(file.unwrap().path()).unwrap();
        stored.push_str(&String::from_utf8_lossy(&bytes));
    }
    assert!(stored.contains("iPhone"), "the phone itself was not found");
    assert!(!stored.contains(key));
    assert!(!stored.contains(&code));
}

#[tokio::test]
async fn an_expired_or_withdrawn_code_pairs_nothing() {
    let fixture = Fixture::serving(None).await;
    let code = fixture.code().await;
    fixture.clock.advance(SignedDuration::from_mins(10));
    assert_eq!(fixture.pair(&code).await.0, 403);

    let code = fixture.code().await;
    fixture.service.cancel_pairing().await;
    assert_eq!(fixture.pair(&code).await.0, 403);
    assert!(fixture.service.status().await.unwrap().phones.is_empty());
}

#[tokio::test]
async fn five_wrong_codes_end_the_pairing() {
    let fixture = Fixture::serving(None).await;
    let code = fixture.code().await;
    for _ in 0..4 {
        assert_eq!(fixture.pair(wrong(&code)).await.0, 403);
    }
    assert_eq!(
        fixture.pair(&code).await.0,
        200,
        "the fifth try still counts"
    );

    let code = fixture.code().await;
    for _ in 0..5 {
        assert_eq!(fixture.pair(wrong(&code)).await.0, 403);
    }
    assert_eq!(
        fixture.pair(&code).await.0,
        403,
        "the right code came too late"
    );
}

#[tokio::test]
async fn a_removed_phone_is_refused() {
    let fixture = Fixture::serving(None).await;
    let removed = fixture.paired().await;
    let kept = fixture.paired().await;
    let phones = fixture.service.status().await.unwrap().phones;
    fixture
        .service
        .remove_phone(&phones.first().unwrap().id)
        .await
        .unwrap();

    // Phones paired in the same moment list in either order.
    let answers = [fixture.read(&removed).await, fixture.read(&kept).await];
    assert_eq!(answers.iter().filter(|status| **status == 401).count(), 1);
    assert_eq!(answers.iter().filter(|status| **status == 200).count(), 1);
}

#[tokio::test]
async fn a_missing_repeated_or_other_login_is_refused_even_when_paired() {
    let fixture = Fixture::serving(Some(LOGIN)).await;
    let host = format!("Host: {HOST}");
    let right = format!("Tailscale-User-Login: {LOGIN}");
    let other = "Tailscale-User-Login: someone@example.test";
    let code = fixture.code().await;
    let origin = format!("Origin: https://{HOST}");
    let headers = [&host, &right, &origin, "Content-Type: application/json"];
    let body = format!(r#"{{"code":"{code}"}}"#);
    let (_, answer) = fixture.send("POST /api/pair", &headers, &body).await;
    let cookie = format!("Cookie: {}", cookie_of(&answer).unwrap());

    for (login, expected) in [
        (vec![right.as_str()], 200),
        (vec![], 403),
        (vec![other], 403),
        (vec![right.as_str(), other], 403),
    ] {
        let mut headers = vec![host.as_str(), cookie.as_str()];
        headers.extend(&login);
        let (status, _) = fixture.send("GET /api/snapshot", &headers, "").await;
        assert_eq!(status, expected, "{login:?}");
        let (status, _) = fixture.send("GET /", &headers, "").await;
        assert_eq!(status, expected, "{login:?}");
    }
}

#[tokio::test]
async fn a_request_for_another_address_is_refused() {
    let fixture = Fixture::serving(None).await;
    let ours = format!("Host: {HOST}");
    let not_ports = ["443@attacker.example", "", "0", "65536", "+443", "1:443"]
        .map(|port| format!("Host: {HOST}:{port}"));
    for header in &not_ports {
        let (status, _) = fixture.send("GET /", &[header], "").await;
        assert_eq!(status, 421, "{header}");
    }
    for headers in [
        vec!["Host: attacker.example"],
        vec!["Host: 192.168.1.20.attacker.example"],
        vec!["Host: my-computer.example.ts.net.attacker.example"],
        vec![ours.as_str(), "Host: attacker.example"],
        vec![],
    ] {
        let (status, _) = fixture.send("GET /", &headers, "").await;
        assert_eq!(status, 421, "{headers:?}");
    }
    let with_port = format!("Host: {HOST}:443");
    assert_eq!(fixture.send("GET /", &[&with_port], "").await.0, 200);
}

#[tokio::test]
async fn another_site_cannot_send_a_code_and_nothing_else_is_accepted() {
    let fixture = Fixture::serving(None).await;
    let code = fixture.code().await;
    let host = format!("Host: {HOST}");
    let own = format!("Origin: https://{HOST}");
    let body = format!(r#"{{"code":"{code}"}}"#);
    for headers in [
        vec![
            host.as_str(),
            "Origin: https://attacker.example",
            "Content-Type: application/json",
        ],
        vec![host.as_str(), "Content-Type: application/json"],
        vec![host.as_str(), own.as_str(), "Content-Type: text/plain"],
    ] {
        let (status, _) = fixture.send("POST /api/pair", &headers, &body).await;
        assert_eq!(status, 403, "{headers:?}");
    }
    for (line, expected) in [
        ("POST /api/snapshot", 405),
        ("DELETE /api/snapshot", 405),
        ("PUT /", 405),
        ("GET /api/accounts", 404),
        ("GET /../quota.sqlite", 404),
    ] {
        assert_eq!(fixture.send(line, &[&host], "").await.0, expected, "{line}");
    }
}

#[tokio::test]
async fn a_visit_is_recorded_and_renews_the_cookie() {
    let fixture = Fixture::serving(None).await;
    let cookie = fixture.paired().await;
    let host = format!("Host: {HOST}");
    let sent = format!("Cookie: {cookie}");
    let (_, soon) = fixture.send("GET /api/snapshot", &[&host, &sent], "").await;
    assert_eq!(cookie_of(&soon), None);

    fixture.clock.advance(SignedDuration::from_mins(6));
    let (_, later) = fixture.send("GET /api/snapshot", &[&host, &sent], "").await;
    assert_eq!(cookie_of(&later), Some(cookie));
    let phones = fixture.service.status().await.unwrap().phones;
    assert_eq!(
        phones.first().unwrap().last_seen_at,
        start() + SignedDuration::from_mins(6)
    );
}
