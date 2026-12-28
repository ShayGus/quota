//! How a phone reaches the page, driven over real connections.
//!
//! Intent, from the request behind this change: the page answers on every
//! network this computer is on once the person has picked one of its addresses,
//! and answers to no name but its own. From its review: a page an earlier
//! version left on stays on this computer until then, a public address of the
//! computer never answers, a port another program has on one network is taken,
//! a QR code holds an address Quota itself answers at, and a change of the
//! settings takes the page from no phone that has it. Kept from the plan before it: a
//! taken port does not stop a first setup, and a saved sign-in limit stays in
//! force until it is removed.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

use jiff::SignedDuration;
use quota_contracts::{PhoneAddressKind, PhonePageState};
use quota_core::ports::StoredPhone;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream};

use super::addresses::{Tailnet, networks};
use super::server::Ends;
use super::tests::{EmptyOverview, Fixture, HOST, LOGIN, cookie_of, start};
use super::{http, server};

const COMPUTER: &str = "my-computer.example.ts.net";
const HERE: [u8; 4] = [192, 168, 1, 20];

/// What the fixture's page answers once every network may ask, on a computer
/// Tailscale calls [`COMPUTER`]. It has no listener.
async fn site(fixture: &Fixture) -> server::Site {
    let mut config = fixture.service.running.lock().await.config.clone();
    config.every_network = true;
    server::Site {
        config,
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

/// Said by each test whose page opens every network, or would if it failed.
fn may_open_every_network() {
    let networks_are = std::env::var("QUOTA_TEST_NETWORKS").unwrap_or_default();
    assert!(
        ["made-up", "disposable"].contains(&networks_are.as_str()),
        "this would open a port on your networks; run it with tools/made-up-networks.sh"
    );
}

#[tokio::test]
#[ignore = "opens a port on every network; tools/made-up-networks.sh gives it made-up ones"]
async fn a_page_left_on_stays_on_this_computer_until_an_address_is_picked() {
    may_open_every_network();
    let fixture = Fixture::serving(None).await;
    let mut settings = fixture.service.status().await.unwrap().settings;
    let elsewhere = (networks().first().unwrap().address, fixture.port);
    fixture.service.save(settings.clone()).await.unwrap();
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
async fn it_never_answers_at_a_public_address_of_this_computer() {
    let fixture = Fixture::serving(None).await;
    let site = site(&fixture).await;
    for (here, status) in [
        ([10, 8, 0, 2], 200),
        ([172, 31, 0, 2], 200),
        // The first and last numbers Tailscale can give, and their neighbours.
        ([100, 64, 0, 0], 200),
        ([100, 127, 255, 255], 200),
        ([100, 63, 255, 255], 421),
        ([100, 128, 0, 0], 421),
        ([203, 0, 113, 5], 421),
    ] {
        let number = Ipv4Addr::from(here).to_string();
        // Not even when it is asked for by the name the person typed.
        for host in [number.as_str(), HOST] {
            let sent = format!("GET / HTTP/1.1\r\nHost: {host}\r\n\r\n");
            let answer = ask(&site, &sent, [198, 51, 100, 7], here).await;
            assert_eq!(answer.status(), status, "{host} at {number}");
        }
    }
}

/// Windows would otherwise open every network beside the other program, which
/// would keep the visitors of the one it has. Linux and Windows have the whole
/// 127 block, so this has an address beyond the usual one on any computer.
#[cfg(any(windows, target_os = "linux"))]
#[tokio::test]
async fn a_port_another_program_has_on_one_network_is_taken() {
    let addresses = networks().into_iter().map(|network| network.address);
    for address in addresses.chain([Ipv4Addr::new(127, 0, 0, 2)]) {
        // Bound and never listening, so nobody can reach it.
        let other = TcpSocket::new_v4().unwrap();
        other.bind((address, 0).into()).unwrap();
        let port = other.local_addr().unwrap().port();
        assert!(!server::is_unused(port), "{address}");
        let refused = server::listen(port, true).unwrap_err();
        assert_eq!(refused.kind(), std::io::ErrorKind::AddrInUse, "{address}");
        drop(other);
        assert!(server::is_unused(port), "{address}");
    }
}

#[tokio::test]
async fn an_address_counts_as_answering_only_when_quota_answers_there() {
    let fixture = Fixture::serving(None).await;
    let at = format!("127.0.0.1:{}", fixture.port);
    assert!(server::answers(&at, HOST).await);
    // Reached, and refused as not its own.
    assert!(!server::answers(&at, "192.168.1.20:47823").await);
    let closed = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let gone = closed.local_addr().unwrap().to_string();
    drop(closed);
    assert!(!server::answers(&gone, HOST).await);

    // Another program can refuse in the same words, and is not Quota.
    let other = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let there = other.local_addr().unwrap().to_string();
    let refuse = async {
        let (mut visitor, _) = other.accept().await.unwrap();
        // Read whole: closing with bytes unread would reset the connection.
        http::read_request(&mut visitor).await.unwrap();
        let answer = b"HTTP/1.1 401 Unauthorized\r\n\r\n{\"error\":\"unpaired\"}";
        visitor.write_all(answer).await.unwrap();
    };
    let ((), answered) = tokio::join!(refuse, server::answers(&there, HOST));
    assert!(!answered);
}

#[tokio::test]
async fn an_address_this_computer_lost_does_not_answer_because_it_was_typed_too() {
    let fixture = Fixture::serving(None).await;
    // Reserved for documentation, so no computer has it.
    let lost = format!("http://203.0.113.5:{}/", fixture.port);
    let mut settings = fixture.service.status().await.unwrap().settings;
    settings.host_names = vec![lost.clone()];
    fixture.service.save(settings).await.unwrap();
    for (kind, answers) in [
        (PhoneAddressKind::LocalNetwork, false),
        (PhoneAddressKind::TailscaleName, false),
        (PhoneAddressKind::TailscaleAddress, false),
        // Only a proxy of the person's own knows whether this one does.
        (PhoneAddressKind::Own, true),
    ] {
        assert_eq!(fixture.service.answers_at(kind, &lost).await, answers);
    }
}

#[tokio::test]
async fn a_save_in_place_finishes_the_visit_under_way_by_the_new_settings() {
    let fixture = Fixture::serving(Some(LOGIN)).await;
    let mut visit = TcpStream::connect(("127.0.0.1", fixture.port))
        .await
        .unwrap();
    let head = format!("GET / HTTP/1.1\r\nHost: {HOST}\r\n");
    visit.write_all(head.as_bytes()).await.unwrap();
    // Lets the page take the visit before the settings change.
    assert_eq!(fixture.read("").await, 403);

    let settings = fixture.service.status().await.unwrap().settings;
    let saved = fixture.service.save(settings).await.unwrap();
    assert_eq!(saved.state, PhonePageState::Serving);
    fixture.service.remove_login_limit().await.unwrap();

    visit.write_all(b"\r\n").await.unwrap();
    let mut answer = String::new();
    visit.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200 "), "{answer}");
}

/// The other program is on an address only Linux and Windows have.
#[cfg(any(windows, target_os = "linux"))]
#[tokio::test]
#[ignore = "could open a port on every network; tools/made-up-networks.sh gives it made-up ones"]
async fn a_page_that_cannot_open_every_network_stays_on_this_computer() {
    may_open_every_network();
    let fixture = Fixture::serving(None).await;
    let other = TcpSocket::new_v4().unwrap();
    other
        .bind((Ipv4Addr::new(127, 0, 0, 2), fixture.port).into())
        .unwrap();
    // A proxy's connection, open while the page moves.
    let _visit = TcpStream::connect(("127.0.0.1", fixture.port))
        .await
        .unwrap();
    assert_eq!(fixture.read("").await, 401);

    let mut settings = fixture.service.status().await.unwrap().settings;
    settings.every_network = true;
    fixture.service.save(settings).await.unwrap_err();
    let kept = fixture.service.status().await.unwrap();
    assert_eq!(kept.state, PhonePageState::Serving);
    assert!(!kept.settings.every_network);
    assert_eq!(fixture.read("").await, 401);
}

#[tokio::test]
#[ignore = "could open a port on every network; tools/made-up-networks.sh gives it made-up ones"]
async fn a_page_that_cannot_go_back_either_says_it_is_down() {
    may_open_every_network();
    let fixture = Fixture::serving(None).await;
    // Another program that took the page's port while it moved. No test can
    // come in between, so the page is told that this port was its own.
    let other = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = other.local_addr().unwrap().port();
    fixture.service.running.lock().await.config.port = port;

    let mut settings = fixture.service.status().await.unwrap().settings;
    settings.every_network = true;
    let down = fixture.service.save(settings.clone()).await.unwrap();
    assert!(matches!(down.state, PhonePageState::Failed { .. }));
    assert!(!down.settings.every_network);
    fixture.service.start_pairing().await.unwrap_err();

    drop(other);
    settings.every_network = false;
    let again = fixture.service.save(settings).await.unwrap();
    assert_eq!(again.state, PhonePageState::Serving);
}

/// Opening every network on the port the page has starts with this.
#[tokio::test]
async fn a_page_that_stops_ends_its_visits_and_frees_its_port() {
    let fixture = Fixture::serving(None).await;
    let mut visit = TcpStream::connect(("127.0.0.1", fixture.port))
        .await
        .unwrap();
    assert_eq!(fixture.read("").await, 401);
    let server = fixture.service.running.lock().await.server.take().unwrap();
    server.stop().await;
    assert!(server::is_unused(fixture.port));
    // At once, long before the page gives up on a visitor who says nothing.
    let ended = visit.read_u8();
    let at_once = std::time::Duration::from_secs(2);
    let ended = tokio::time::timeout(at_once, ended).await.unwrap();
    ended.unwrap_err();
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
        fixture.clock.advance(SignedDuration::from_mins(6));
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
