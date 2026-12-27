//! How a phone reaches the page, driven over real connections.
//!
//! Intent, from the request behind this change: the page answers on every
//! network this computer is on once the person has picked one of its addresses,
//! and answers to no name but its own. From its review: a page an earlier
//! version left on stays on this computer until then. Kept from the plan before
//! it: a taken port does not stop a first setup, and a saved sign-in limit
//! stays in force until it is removed.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

use chrono::Duration;
use quota_contracts::{PhoneAddressKind, PhonePageState};
use quota_core::ports::StoredPhone;
use tokio::net::{TcpListener, TcpStream};

use super::addresses::{Tailnet, networks};
use super::server::Ends;
use super::tests::{EmptyOverview, Fixture, HOST, LOGIN, cookie_of, start};
use super::{http, server};

const COMPUTER: &str = "my-computer.example.ts.net";
const HERE: [u8; 4] = [192, 168, 1, 20];

/// The fixture's server, on a computer Tailscale calls [`COMPUTER`].
async fn site(fixture: &Fixture) -> server::Site {
    server::Site {
        config: fixture.service.running.lock().await.config.clone(),
        repository: fixture.service.repository.clone(),
        source: Arc::new(EmptyOverview),
        clock: Arc::new(fixture.clock.clone()),
        pairing: fixture.service.pairing.clone(),
        tailnet: Arc::new(Tailnet::named(COMPUTER)),
    }
}

/// What `site` answers a visitor who reached this computer at `here`.
async fn ask(site: &server::Site, sent: &str, visitor: [u8; 4], here: [u8; 4]) -> http::Response {
    let request = http::read_request(&mut sent.as_bytes()).await.unwrap();
    let ends = Ends {
        visitor: IpAddr::from(visitor),
        here: IpAddr::from(here),
    };
    site.answer(&request, ends).await
}

/// An address only a listener on every network answers at. Linux and Windows
/// have the whole 127 block, for a computer on no network.
fn beyond_this_computer() -> Ipv4Addr {
    networks()
        .first()
        .map_or(Ipv4Addr::new(127, 0, 0, 2), |network| network.address)
}

#[tokio::test]
async fn a_page_left_on_stays_on_this_computer_until_an_address_is_picked() {
    let fixture = Fixture::serving(None).await;
    let mut settings = fixture.service.status().await.unwrap().settings;
    // As an earlier version leaves it.
    settings.every_network = false;
    fixture.service.save(settings.clone()).await.unwrap();
    let elsewhere = (beyond_this_computer(), fixture.port);
    let host = format!("Host: {HOST}");

    fixture.service.restore().await;
    TcpStream::connect(elsewhere).await.unwrap_err();
    assert_eq!(fixture.send("GET /", &[&host], "").await.0, 200);
    // Neither another save nor the end of a limit opens it.
    fixture.service.save(settings.clone()).await.unwrap();
    fixture.service.remove_login_limit().await.unwrap();
    TcpStream::connect(elsewhere).await.unwrap_err();

    settings.every_network = true;
    fixture.service.save(settings).await.unwrap();
    TcpStream::connect(elsewhere).await.unwrap();
    fixture.service.restore().await;
    TcpStream::connect(elsewhere).await.unwrap();
}

#[tokio::test]
async fn it_answers_to_its_own_addresses_and_to_no_other() {
    let fixture = Fixture::serving(None).await;
    let mut site = site(&fixture).await;
    for (host, status) in [
        ("192.168.1.20:47823", 200),
        ("My-Computer.Example.ts.net:47823", 200),
        (HOST, 200),
        // A neighbour's number, another network's, and this computer alone.
        ("192.168.1.21:47823", 421),
        ("203.0.113.5:47823", 421),
        ("127.0.0.1:47823", 421),
        ("other-computer.example.ts.net:47823", 421),
        ("evil.example", 421),
    ] {
        let sent = format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n");
        let answer = ask(&site, &sent, [192, 168, 1, 66], HERE).await;
        assert_eq!(answer.status(), status, "{host}");
    }
    // A page on this computer alone answers only to what the person typed.
    site.config.every_network = false;
    for (host, status) in [("192.168.1.20:47823", 421), (COMPUTER, 421), (HOST, 200)] {
        let sent = format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n");
        let answer = ask(&site, &sent, [127, 0, 0, 1], HERE).await;
        assert_eq!(answer.status(), status, "{host}");
    }
}

#[tokio::test]
async fn a_phone_on_plain_http_pairs_and_stays_paired() {
    let fixture = Fixture::serving(None).await;
    let site = site(&fixture).await;
    let phone = [192, 168, 1, 66];
    for host in ["192.168.1.20:47823", "my-computer.example.ts.net:47823"] {
        let code = fixture.code().await;
        let body = format!(r#"{{"code":"{code}"}}"#);
        let typed = |origin: &str| {
            format!(
                "POST /api/pair HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\n\
                 Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
        };
        // Neither another address of this computer nor a scheme it does not
        // serve is where this page's own script runs.
        for origin in [
            "http://192.168.1.21:47823".to_owned(),
            "http://192.168.1.20".to_owned(),
            format!("https://{host}"),
        ] {
            let refused = ask(&site, &typed(&origin), phone, HERE).await;
            assert_eq!(refused.status(), 403, "{origin}");
        }
        let paired = ask(&site, &typed(&format!("http://{host}")), phone, HERE).await;
        assert_eq!(paired.status(), 200);
        let mut answer = Vec::new();
        http::write_response(&mut answer, &paired).await.unwrap();
        let answer = String::from_utf8(answer).unwrap();
        let line = answer
            .lines()
            .find(|line| line.starts_with("Set-Cookie: quota_phone="))
            .unwrap();
        assert!(line.contains("; HttpOnly") && line.contains("; SameSite=Strict"));
        // A browser on plain HTTP throws such a cookie away.
        assert!(!line.contains("Secure"), "{line}");

        let cookie = cookie_of(&answer).unwrap();
        fixture.clock.advance(Duration::minutes(6));
        let read =
            format!("GET /api/snapshot HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\n\r\n");
        let page = ask(&site, &read, phone, HERE).await;
        assert_eq!(page.status(), 200);
        let mut renewed = Vec::new();
        http::write_response(&mut renewed, &page).await.unwrap();
        let renewed = String::from_utf8_lossy(&renewed);
        assert!(renewed.contains("Set-Cookie: quota_phone="), "{renewed}");
    }
}

#[tokio::test]
async fn a_first_page_moves_off_a_taken_port_and_a_paired_one_does_not() {
    // A Quota on this computer may hold the usual port instead, and may leave
    // it at any moment. Only a port this test holds is sure to be taken.
    let held = TcpListener::bind(("127.0.0.1", 47_823)).await;
    let usual = if held.is_ok() { 47_824 } else { 47_823 };
    let fixture = Fixture::stopped().await;
    let mut settings = fixture.service.status().await.unwrap().settings;
    settings.enabled = true;
    let on = fixture.service.save(settings.clone()).await.unwrap();
    assert_eq!(on.state, PhonePageState::Serving);
    let moved = on.settings.port;
    assert!((usual..=47_833).contains(&moved), "{moved}");

    let phone = StoredPhone {
        id: "phone-1".to_owned(),
        label: "iPhone".to_owned(),
        paired_at: start(),
        last_seen_at: start(),
    };
    fixture
        .service
        .repository
        .add_phone(&phone, "hash")
        .await
        .unwrap();
    settings.enabled = false;
    fixture.service.save(settings.clone()).await.unwrap();
    settings.enabled = true;
    let again = fixture.service.save(settings).await.unwrap();
    assert_eq!(again.settings.port, 47_823);
    if held.is_ok() {
        assert!(matches!(again.state, PhonePageState::Failed { .. }));
    }
}

#[tokio::test]
async fn a_saved_limit_admits_its_own_sign_in_through_a_proxy_here_and_no_other() {
    let fixture = Fixture::serving(Some(LOGIN)).await;
    let site = site(&fixture).await;
    for (visitor, login, expected) in [
        // Past the limit, and only asked for a code.
        ([127, 0, 0, 1], LOGIN, 401),
        ([127, 0, 0, 1], "someone@example.test", 403),
        // From anywhere else, the visitor wrote the header themselves.
        ([192, 168, 1, 66], LOGIN, 403),
    ] {
        let sent = format!(
            "GET /api/snapshot HTTP/1.1\r\nHost: {HOST}\r\nTailscale-User-Login: {login}\r\n\r\n"
        );
        let answer = ask(&site, &sent, visitor, HERE).await;
        assert_eq!(answer.status(), expected, "{login} from {visitor:?}");
    }
}

#[tokio::test]
async fn a_saved_limit_outlives_every_save_until_it_is_removed() {
    let fixture = Fixture::serving(Some(LOGIN)).await;
    // Only an address Tailscale Serve carries can meet the limit.
    let listed = fixture.service.addresses().await;
    assert_eq!(listed.len(), 1);
    assert_eq!(listed.first().unwrap().kind, PhoneAddressKind::Own);

    let mut settings = fixture.service.status().await.unwrap().settings;
    settings.enabled = false;
    fixture.service.save(settings.clone()).await.unwrap();
    settings.enabled = true;
    fixture.service.save(settings).await.unwrap();
    fixture.service.restore().await;
    let kept = fixture.service.status().await.unwrap();
    assert_eq!(kept.tailscale_login.as_deref(), Some(LOGIN));
    let host = format!("Host: {HOST}");
    assert_eq!(fixture.send("GET /", &[&host], "").await.0, 403);

    let ended = fixture.service.remove_login_limit().await.unwrap();
    assert_eq!(ended.tailscale_login, None);
    assert_eq!(fixture.send("GET /", &[&host], "").await.0, 200);
    fixture.service.restore().await;
    let after = fixture.service.status().await.unwrap();
    assert_eq!(after.tailscale_login, None);
}
