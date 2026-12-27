//! From the switch to a working address, against a stand-in for Tailscale.
//!
//! Intent, from the approved plan for the phone setup: turning the page on is
//! enough; what Serve already holds is read first and never replaced; an
//! address Funnel made public is never used; turning the page off removes only
//! Quota's own entry; a saved sign-in limit lasts until it is removed.
//!
//! The stand-in carries out the program's calls on a list in a folder, and a
//! small door carries requests by that list as Serve does, its sign-in header
//! included. The real program is outside these tests.

use std::path::Path;
use std::time::Duration;

use quota_contracts::{
    PhonePageSettings, PhonePageState, PhonePairing, PhonePairingCode, PhoneProblem,
};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::address::{Reach, no_answer, ports_taken, public};
use super::tailscale::{Answer, Tailscale};
use super::tests::{Fixture, LOGIN};

#[expect(
    unreachable_pub,
    reason = "the stand-in program compiles this file as its own"
)]
#[path = "../../tests/stand_in/tailscale.rs"]
mod tailscale;

pub(super) const NAME: &str = "my-computer.example.ts.net";
const SET_443: &str = "serve --bg --https=443";

/// Answers one call as the program would.
pub(super) fn stand_in(folder: &Path, arguments: &[&str]) -> Answer {
    let arguments: Vec<String> = arguments.iter().map(|word| (*word).to_owned()).collect();
    let answer = tailscale::answer(folder, &arguments).unwrap();
    Answer {
        success: answer.success,
        stdout: answer.stdout.into_bytes(),
        stderr: answer.stderr.into_bytes(),
    }
}

/// A computer with Tailscale connected and nothing in Serve.
pub(super) struct Computer {
    pub(super) page: Fixture,
}

impl Computer {
    pub(super) async fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("quota-setup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let computer = Self {
            page: Fixture::over(folder.clone(), reach(&folder, door(&folder).await)).await,
        };
        computer.write(
            "status.json",
            &json!({
                "BackendState": "Running",
                "Self": { "DNSName": format!("{NAME}."), "UserID": 1 },
                "CertDomains": [NAME],
                "TailscaleIPs": [],
                "User": { "1": { "LoginName": LOGIN } },
            }),
        );
        computer
    }

    /// The same computer after Quota was closed and opened again.
    pub(super) async fn restarted(self) -> Self {
        let folder = self.page.directory.clone();
        let keep = std::env::temp_dir().join(format!("quota-setup-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&keep).unwrap();
        for file in std::fs::read_dir(&folder).unwrap() {
            let file = file.unwrap();
            std::fs::copy(file.path(), keep.join(file.file_name())).unwrap();
        }
        // The port is free again once the first page's server has ended.
        let server = self.page.service.running.lock().await.server.take();
        if let Some(server) = server {
            server.abort();
            drop(server.await);
        }
        drop(self);
        let page = Fixture::over(keep.clone(), reach(&keep, door(&keep).await)).await;
        page.service.restore().await;
        Self { page }
    }

    pub(super) fn write(&self, file: &str, content: &Value) {
        std::fs::write(self.page.directory.join(file), content.to_string()).unwrap();
    }

    pub(super) fn serve(&self) -> Value {
        tailscale::held(&self.page.directory).unwrap()
    }

    pub(super) fn calls(&self) -> String {
        std::fs::read_to_string(self.page.directory.join("calls.txt")).unwrap_or_default()
    }

    pub(super) async fn settings(&self) -> PhonePageSettings {
        self.page.service.status().await.unwrap().settings
    }

    /// Presses the switch, on a port of the test's own.
    pub(super) async fn switch(&self, enabled: bool) -> PhonePageState {
        let mut settings = self.settings().await;
        settings.enabled = enabled;
        if enabled {
            settings.port = free_port().await;
        }
        self.page.service.save(settings).await.unwrap().state
    }

    pub(super) async fn pair(&self) -> PhonePairing {
        self.page.service.start_pairing().await.unwrap()
    }

    pub(super) async fn ready(&self) -> PhonePairingCode {
        match self.pair().await {
            PhonePairing::Ready(code) => code,
            other => panic!("no code: {other:?}\n{}", self.calls()),
        }
    }
}

fn reach(folder: &Path, door: String) -> Reach {
    Reach {
        tailscale: Tailscale::Folder(folder.to_owned()),
        door: Some(door),
        patience: Duration::from_secs(5),
    }
}

pub(super) fn entry(port: u16, target: &str) -> Value {
    json!({
        "TCP": { port.to_string(): { "HTTPS": true } },
        "Web": { format!("{NAME}:{port}"): { "Handlers": { "/": { "Proxy": target } } } },
    })
}

pub(super) fn page_at(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

pub(super) async fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap().port()
}

/// Carries each request to where Serve's list says, as the person signed in on
/// this computer, and drops one for an address the list does not hold.
async fn door(folder: &Path) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let folder = folder.to_owned();
    tokio::spawn(async move {
        while let Ok((visitor, _)) = listener.accept().await {
            let folder = folder.clone();
            tokio::spawn(async move { carry(visitor, &folder).await });
        }
    });
    address
}

async fn carry(mut visitor: TcpStream, folder: &Path) -> Option<()> {
    let mut request = String::new();
    while !request.ends_with("\r\n\r\n") {
        let mut chunk = [0_u8; 1024];
        let count = visitor.read(&mut chunk).await.ok().filter(|n| *n > 0)?;
        request.push_str(&String::from_utf8_lossy(chunk.get(..count)?));
    }
    let host = request.lines().find_map(|line| {
        line.to_ascii_lowercase()
            .strip_prefix("host: ")
            .map(str::to_owned)
    })?;
    let key = if host.contains(':') {
        host
    } else {
        format!("{host}:443")
    };
    let list = tailscale::held(folder).ok()?;
    let target = list["Web"][&key]["Handlers"]["/"]["Proxy"].as_str()?;
    let mut page = TcpStream::connect(target.strip_prefix("http://")?)
        .await
        .ok()?;
    let signed_in = request.replacen(
        "\r\n",
        &format!("\r\nTailscale-User-Login: {LOGIN}\r\nConnection: close\r\n"),
        1,
    );
    page.write_all(signed_in.as_bytes()).await.ok()?;
    tokio::io::copy(&mut page, &mut visitor).await.ok()?;
    Some(())
}

#[tokio::test]
async fn turning_the_page_on_gives_an_address_that_answers_and_off_removes_it() {
    let computer = Computer::new().await;
    // Nothing is asked of Tailscale before the person turns the page on.
    computer.page.service.restore().await;
    assert_eq!(computer.calls(), "");

    computer.switch(true).await;
    let code = computer.ready().await;
    assert_eq!(code.address, format!("https://{NAME}/"));
    assert!(!code.address.contains(&code.code));
    let port = computer.settings().await.port;
    assert_eq!(computer.serve(), entry(443, &page_at(port)));

    assert_eq!(computer.switch(false).await, PhonePageState::Off);
    assert_eq!(computer.serve(), json!({}));
    assert!(!computer.calls().contains("funnel"), "{}", computer.calls());
}

#[tokio::test]
async fn an_entry_already_there_is_left_alone_and_the_next_port_is_used() {
    let computer = Computer::new().await;
    let other = entry(443, "http://127.0.0.1:3000");
    computer.write("serve.json", &other);
    computer.switch(true).await;
    assert_eq!(
        computer.ready().await.address,
        format!("https://{NAME}:8443/")
    );
    assert_eq!(
        computer.serve()["Web"][format!("{NAME}:443")],
        other["Web"][format!("{NAME}:443")]
    );
    computer.switch(false).await;
    assert_eq!(computer.serve(), other);
}

#[tokio::test]
async fn every_kind_of_use_counts_as_taken_and_nothing_is_changed() {
    let taken = |port: u16| {
        [
            json!({ "TCP": { port.to_string(): { "TCPForward": "127.0.0.1:22" } } }),
            entry(port, "http://127.0.0.1:3000"),
            json!({ "AllowFunnel": { format!("{NAME}:{port}"): true } }),
            json!({ "Foreground": { "session": entry(port, "http://127.0.0.1:3000") } }),
        ]
    };
    for (first, second) in taken(443).into_iter().zip(taken(8443)) {
        let mut both = first.clone();
        merge(&mut both, &second);
        let computer = Computer::new().await;
        computer.write("serve.json", &both);
        computer.switch(true).await;
        assert_eq!(
            computer.pair().await,
            PhonePairing::NotReady(ports_taken()),
            "{both}"
        );
        assert_eq!(computer.serve(), both);
        assert!(!computer.calls().contains("--bg"), "{both}");
    }
}

/// Serve would take that program's visitors without a word.
#[tokio::test]
async fn a_port_another_program_answers_on_is_left_to_it() {
    let computer = Computer::new().await;
    let file = computer.page.directory.join("status.json");
    let mut status: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    status["TailscaleIPs"] = json!(["127.0.0.1"]);
    computer.write("status.json", &status);
    let other = entry(443, "http://127.0.0.1:3000");
    computer.write("serve.json", &other);
    // This test's own, unless something here already holds the port.
    let program = TcpListener::bind(("127.0.0.1", 8443)).await;
    computer.switch(true).await;
    assert_eq!(computer.pair().await, PhonePairing::NotReady(ports_taken()));
    assert_eq!(computer.serve(), other);
    drop(program);
}

fn merge(into: &mut Value, from: &Value) {
    if let (Some(into), Some(from)) = (into.as_object_mut(), from.as_object()) {
        for (key, value) in from {
            merge(into.entry(key).or_insert_with(|| json!({})), value);
        }
    } else {
        *into = from.clone();
    }
}

#[tokio::test]
async fn an_address_funnel_makes_public_is_never_used() {
    // Published before Quota looked, by either kind of entry.
    for port in [443_u16, 10_000] {
        let computer = Computer::new().await;
        computer.switch(true).await;
        let page = computer.settings().await.port;
        let mut site = entry(port, &page_at(page));
        site["AllowFunnel"] = json!({ format!("{NAME}:{port}"): true });
        let forward = json!({
            "TCP": { port.to_string(): { "TCPForward": format!("127.0.0.1:{page}") } },
            "AllowFunnel": { format!("{NAME}:{port}"): true },
        });
        for list in [site, forward] {
            computer.write("serve.json", &list);
            assert_eq!(computer.pair().await, PhonePairing::NotReady(public()));
            assert_eq!(computer.serve(), list, "Quota changed another's entry");
        }
        assert!(!computer.calls().contains("--bg"));
    }
}

#[tokio::test]
async fn an_address_made_public_while_quota_sets_it_is_taken_back() {
    let computer = Computer::new().await;
    computer.write("make-public", &json!(true));
    computer.switch(true).await;
    assert_eq!(computer.pair().await, PhonePairing::NotReady(public()));
    assert_eq!(computer.serve(), json!({}));
    let port = computer.settings().await.port;
    TcpStream::connect(("127.0.0.1", port)).await.unwrap_err();
}

#[tokio::test]
async fn a_page_published_later_stops_answering() {
    let computer = Computer::new().await;
    computer.switch(true).await;
    computer.ready().await;
    let mut list = computer.serve();
    list["AllowFunnel"] = json!({ format!("{NAME}:443"): true });
    computer.write("serve.json", &list);
    assert_eq!(computer.pair().await, PhonePairing::NotReady(public()));
    let port = computer.settings().await.port;
    TcpStream::connect(("127.0.0.1", port)).await.unwrap_err();
}

#[tokio::test]
async fn what_tailscale_lacks_is_said_and_nothing_is_set() {
    for (changed, problem) in [
        (
            json!({ "BackendState": "NeedsLogin" }),
            PhoneProblem::TailscaleDisconnected,
        ),
        (
            json!({ "BackendState": "Stopped" }),
            PhoneProblem::TailscaleDisconnected,
        ),
        (json!({ "CertDomains": null }), PhoneProblem::HttpsOff),
    ] {
        let computer = Computer::new().await;
        let mut status: Value = serde_json::from_slice(
            &std::fs::read(computer.page.directory.join("status.json")).unwrap(),
        )
        .unwrap();
        for (key, value) in changed.as_object().unwrap() {
            status[key] = value.clone();
        }
        computer.write("status.json", &status);
        computer.switch(true).await;
        assert_eq!(computer.pair().await, PhonePairing::NotReady(problem));
        assert_eq!(computer.serve(), json!({}));
    }
}

/// The words are Tailscale's own, from its command-line source.
#[tokio::test]
async fn a_refused_change_leaves_no_address_behind() {
    let refusals = [
        (
            "sending serve config: Access denied: serve config denied\n\nUse 'sudo tailscale serve --bg'.\nTo not require root, use 'sudo tailscale set --operator=$USER' once.",
            if cfg!(unix) {
                PhoneProblem::NotPermitted
            } else {
                no_answer()
            },
        ),
        (
            "Serve is not enabled on your tailnet.\nTo enable, visit:",
            PhoneProblem::HttpsOff,
        ),
    ];
    for (words, problem) in refusals {
        let computer = Computer::new().await;
        std::fs::write(computer.page.directory.join("refuse.txt"), words).unwrap();
        computer.switch(true).await;
        assert_eq!(computer.pair().await, PhonePairing::NotReady(problem));
        let status = computer.page.service.status().await.unwrap();
        assert_eq!(status.state, PhonePageState::NeedsAddress);
        assert_eq!(status.pairing_expires_at, None);
    }
}

#[tokio::test]
async fn no_code_is_given_while_the_address_does_not_answer() {
    let mut computer = Computer::new().await;
    computer.page.service.reach.door = Some(page_at(free_port().await));
    computer.page.service.reach.patience = Duration::from_millis(100);
    computer.switch(true).await;
    assert_eq!(computer.pair().await, PhonePairing::NotReady(no_answer()));
    assert_eq!(
        computer
            .page
            .service
            .status()
            .await
            .unwrap()
            .pairing_expires_at,
        None
    );
    // The next try finds the same entry instead of adding another.
    computer.page.service.reach.door = Some(door(&computer.page.directory).await);
    computer.page.service.reach.patience = Duration::from_secs(5);
    computer.ready().await;
    assert_eq!(computer.calls().matches(SET_443).count(), 1);
}

#[tokio::test]
async fn turning_the_page_off_ends_a_check_still_waiting() {
    let mut computer = Computer::new().await;
    computer.page.service.reach.door = Some(page_at(free_port().await));
    computer.page.service.reach.patience = Duration::from_secs(60);
    computer.switch(true).await;
    let (pairing, state) = tokio::join!(computer.pair(), async {
        while !computer.calls().contains(SET_443) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        computer.switch(false).await
    });
    assert_eq!(pairing, PhonePairing::Withdrawn);
    assert_eq!(state, PhonePageState::Off);
    assert_eq!(computer.serve(), json!({}));
}
