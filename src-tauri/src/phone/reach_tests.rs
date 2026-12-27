//! How a phone reaches the page, driven over real connections.
//!
//! Intent, from the request behind this change: the page answers on every
//! network this computer is on, and the person picks which address the QR code
//! holds. Kept from the plan before it: a taken port does not stop a first
//! setup, and a saved sign-in limit stays in force until it is removed.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

use chrono::Duration;
use quota_contracts::{PhoneAddressKind, PhonePageState};
use quota_core::ports::StoredPhone;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::addresses::local_network;
use super::tests::{EmptyOverview, Fixture, HOST, LOGIN, cookie_of, start};
use super::{http, server};

#[tokio::test]
async fn it_answers_on_every_network_at_the_address_it_shows() {
    let fixture = Fixture::stopped().await;
    let mut settings = fixture.service.status().await.unwrap().settings;
    settings.enabled = true;
    settings.host_names = vec!["http://Desk.Example.com:80/".to_owned(), HOST.to_owned()];
    // Read back, because the usual port may be taken here.
    settings.port = server::listen(0)
        .await
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let port = settings.port;
    fixture.service.save(settings).await.unwrap();

    // Without a network there is no such address, and nothing to list.
    let network = local_network();
    let mut expected = vec![
        (PhoneAddressKind::Own, "http://desk.example.com/".to_owned()),
        (PhoneAddressKind::Own, format!("https://{HOST}/")),
    ];
    if let Some(ip) = network {
        let url = format!("http://{ip}:{port}/");
        expected.insert(0, (PhoneAddressKind::LocalNetwork, url));
    }
    let listed = fixture.service.addresses().await;
    let listed: Vec<_> = listed.into_iter().map(|at| (at.kind, at.url)).collect();
    assert_eq!(listed, expected);

    // Another loopback number stands for a network when there is none. A
    // listener on this computer alone would refuse it.
    let elsewhere = network.unwrap_or(Ipv4Addr::new(127, 0, 0, 2));
    let mut stream = TcpStream::connect((elsewhere, port)).await.unwrap();
    let asked = format!("GET / HTTP/1.1\r\nHost: {elsewhere}:{port}\r\n\r\n");
    stream.write_all(asked.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200 "), "{answer}");
}

#[tokio::test]
async fn a_phone_on_plain_http_pairs_and_stays_paired() {
    let fixture = Fixture::serving(None).await;
    for host in [
        format!("192.168.1.20:{}", fixture.port),
        format!("my-computer.example.ts.net:{}", fixture.port),
    ] {
        let code = fixture.code().await;
        let host_line = format!("Host: {host}");
        let headers = [
            &host_line,
            &format!("Origin: http://{host}"),
            "Content-Type: application/json",
        ];
        let body = format!(r#"{{"code":"{code}"}}"#);
        let (status, answer) = fixture.send("POST /api/pair", &headers, &body).await;
        assert_eq!(status, 200, "{answer}");
        let line = answer
            .lines()
            .find(|line| line.starts_with("Set-Cookie: quota_phone="))
            .unwrap();
        assert!(line.contains("; HttpOnly") && line.contains("; SameSite=Strict"));
        // A browser on plain HTTP throws such a cookie away.
        assert!(!line.contains("Secure"), "{line}");

        let cookie = format!("Cookie: {}", cookie_of(&answer).unwrap());
        fixture.clock.advance(Duration::minutes(6));
        let (status, renewed) = fixture
            .send("GET /api/snapshot", &[&host_line, &cookie], "")
            .await;
        assert_eq!(status, 200);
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
async fn a_login_is_believed_only_from_this_computer() {
    let fixture = Fixture::serving(Some(LOGIN)).await;
    let site = server::Site {
        config: fixture.service.running.lock().await.config.clone(),
        repository: fixture.service.repository.clone(),
        source: Arc::new(EmptyOverview),
        clock: Arc::new(fixture.clock.clone()),
        pairing: fixture.service.pairing.clone(),
    };
    let sent = format!(
        "GET /api/snapshot HTTP/1.1\r\nHost: {HOST}\r\nTailscale-User-Login: {LOGIN}\r\n\r\n"
    );
    let request = http::read_request(&mut sent.as_bytes()).await.unwrap();
    for (visitor, expected) in [([127, 0, 0, 1], 401), ([192, 168, 1, 66], 403)] {
        let answer = site.answer(&request, IpAddr::from(visitor)).await;
        assert_eq!(answer.status(), expected, "{visitor:?}");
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
