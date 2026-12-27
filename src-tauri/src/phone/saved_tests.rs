//! What is kept across saves, restarts and versions, against the same stand-in
//! for Tailscale as `setup_tests`.
//!
//! Intent, from the approved plan for the phone setup: a page turned on in an
//! earlier version gets its address too; a saved sign-in limit is enforced and
//! kept through every save until it is removed; another private network leaves
//! Tailscale alone.

use quota_contracts::{PhonePairing, PhoneProblem};
use quota_core::ports::PhonePageConfig;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::setup_tests::{Computer, NAME, entry, free_port, page_at};
use super::tests::LOGIN;

/// Puts a row an earlier version saved into the database.
async fn saved_before(computer: &Computer, config: PhonePageConfig) {
    computer.page.service.store(&config).await.unwrap();
    computer.page.service.restore().await;
}

#[tokio::test]
async fn a_page_an_earlier_version_left_on_gets_its_address_when_a_phone_is_paired() {
    let computer = Computer::new().await;
    let port = free_port().await;
    saved_before(
        &computer,
        PhonePageConfig {
            enabled: true,
            port,
            host_names: vec![NAME.to_owned()],
            tailscale_login: None,
            tailscale_address: None,
        },
    )
    .await;
    assert!(computer.settings().await.host_names.is_empty());
    assert_eq!(computer.ready().await.address, format!("https://{NAME}/"));
    assert_eq!(computer.serve(), entry(443, &page_at(port)));
}

#[tokio::test]
async fn an_entry_the_person_made_for_the_page_is_used_as_it_is() {
    let computer = Computer::new().await;
    computer.switch(true).await;
    let port = computer.settings().await.port;
    let made = entry(8443, &format!("http://localhost:{port}"));
    computer.write("serve.json", &made);
    assert_eq!(
        computer.ready().await.address,
        format!("https://{NAME}:8443/")
    );
    assert_eq!(computer.serve(), made);
}

#[tokio::test]
async fn a_saved_limit_outlives_every_save_and_restart_until_it_is_removed() {
    let computer = Computer::new().await;
    saved_before(
        &computer,
        PhonePageConfig {
            enabled: true,
            port: free_port().await,
            host_names: vec![NAME.to_owned()],
            tailscale_login: Some("someone@example.test".to_owned()),
            tailscale_address: None,
        },
    )
    .await;
    computer.switch(false).await;
    computer.switch(true).await;
    // The door signs in as somebody else, so the page answers with a refusal,
    // which still proves that the address reaches it.
    computer.ready().await;
    let computer = computer.restarted().await;
    let status = computer.page.service.status().await.unwrap();
    assert_eq!(
        status.tailscale_login.as_deref(),
        Some("someone@example.test")
    );
    let fixture = &computer.page;
    let port = status.settings.port;
    assert_eq!(visit(port, LOGIN).await, 403);
    assert_eq!(visit(port, "someone@example.test").await, 401);

    let waiting = computer.ready().await;
    let status = fixture.service.remove_login_limit().await.unwrap();
    assert_eq!(status.tailscale_login, None);
    assert_eq!(status.pairing_expires_at, Some(waiting.expires_at));
    assert_eq!(visit(port, LOGIN).await, 401);
}

/// Asks the page itself for the readings, signed in to Tailscale as `login`.
async fn visit(port: u16, login: &str) -> u16 {
    let mut page = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let request = format!(
        "GET /api/snapshot HTTP/1.1\r\nHost: {NAME}\r\nTailscale-User-Login: {login}\r\n\r\n"
    );
    page.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    page.read_to_string(&mut answer).await.unwrap();
    answer.split(' ').nth(1).unwrap().parse().unwrap()
}

#[tokio::test]
async fn another_network_leaves_tailscale_alone_and_gives_up_its_entry() {
    let computer = Computer::new().await;
    let mut settings = computer.settings().await;
    settings.enabled = true;
    settings.port = free_port().await;
    settings.host_names = vec!["https://quota.example.com:8444/".to_owned()];
    computer.page.service.save(settings.clone()).await.unwrap();
    assert_eq!(
        computer.ready().await.address,
        "https://quota.example.com:8444/"
    );
    assert_eq!(computer.calls(), "");

    // A page that was on Tailscale first takes its entry with it.
    settings.host_names = Vec::new();
    computer.page.service.save(settings.clone()).await.unwrap();
    computer.ready().await;
    settings.host_names = vec!["quota.example.com".to_owned()];
    computer.page.service.save(settings).await.unwrap();
    assert_eq!(computer.serve(), json!({}));
}

#[tokio::test]
async fn a_new_port_moves_the_entry() {
    let computer = Computer::new().await;
    computer.switch(true).await;
    computer.ready().await;
    let mut settings = computer.settings().await;
    settings.port = free_port().await;
    computer.page.service.save(settings.clone()).await.unwrap();
    assert_eq!(computer.serve(), json!({}));
    computer.ready().await;
    assert_eq!(computer.serve(), entry(443, &page_at(settings.port)));
}

#[tokio::test]
async fn an_entry_that_could_not_be_removed_is_removed_at_the_next_start() {
    let computer = Computer::new().await;
    computer.switch(true).await;
    computer.ready().await;
    std::fs::write(computer.page.directory.join("refuse.txt"), "busy").unwrap();
    computer.switch(false).await;
    assert_ne!(computer.serve(), json!({}));
    std::fs::remove_file(computer.page.directory.join("refuse.txt")).unwrap();
    let computer = computer.restarted().await;
    assert_eq!(computer.serve(), json!({}));
}

#[tokio::test]
async fn a_first_setup_moves_off_a_taken_port_and_a_later_one_does_not() {
    // A Quota on this computer may hold the usual port instead, and may leave
    // it at any moment. Only a port this test holds is sure to be taken.
    let held = TcpListener::bind(("127.0.0.1", 47_823)).await;
    let usual = if held.is_ok() { 47_824 } else { 47_823 };
    let computer = Computer::new().await;
    let mut settings = computer.settings().await;
    settings.enabled = true;
    computer.page.service.save(settings).await.unwrap();
    computer.ready().await;
    let moved = computer.settings().await.port;
    assert!((usual..=47_833).contains(&moved), "{moved}");
    drop(held);

    let taken = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = taken.local_addr().unwrap().port();
    let mut settings = computer.settings().await;
    settings.port = port;
    computer.page.service.save(settings).await.unwrap();
    let PhonePairing::NotReady(PhoneProblem::NoAddress { reason }) = computer.pair().await else {
        panic!("a taken port was used");
    };
    assert!(reason.contains("Another program is using port"), "{reason}");
}
