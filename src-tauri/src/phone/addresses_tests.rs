//! Intent, from the request behind this change: the person picks this
//! computer's local network address, its Tailscale name or its Tailscale
//! address, and the QR code holds that with the port. From its review: the
//! network a phone is on is listed, whichever one carries the traffic.

use std::net::Ipv4Addr;
use std::path::PathBuf;

use quota_contracts::PhoneAddressKind;
use quota_core::ports::PhonePageConfig;

use super::{Network, OnTailnet, Tailnet, Tailscale, all, private, read_status};

/// A computer whose traffic leaves through a VPN, on Wi-Fi and on Tailscale.
#[tokio::test]
async fn every_private_network_is_listed_and_named_the_busy_one_first() {
    let on = |connection: &str, address: [u8; 4]| Network {
        connection: connection.to_owned(),
        address: Ipv4Addr::from(address),
    };
    let found = [
        on("Loopback", [127, 0, 0, 1]),
        on("Wi-Fi", [192, 168, 1, 20]),
        on("Tailscale", [100, 101, 102, 103]),
        on("Office VPN", [10, 8, 0, 2]),
        on("Modem", [203, 0, 113, 5]),
        on("No lease", [169, 254, 3, 4]),
    ];
    let networks = private(found.into_iter(), Some(Ipv4Addr::new(10, 8, 0, 2)));
    let config = PhonePageConfig {
        enabled: true,
        port: 47_823,
        host_names: vec![
            "http://desk.example.com".to_owned(),
            "quota.example.com".to_owned(),
            // The computer's own, typed. It is listed once, as the computer's.
            "http://192.168.1.20:47823".to_owned(),
        ],
        tailscale_login: None,
        every_network: false,
    };
    let tailnet = Tailnet::new(Tailscale::At(PathBuf::new()));
    let listed: Vec<_> = all(&networks, &tailnet, &config)
        .await
        .into_iter()
        .map(|at| (at.kind, at.connection, at.url))
        .collect();
    let local = |connection: &str, url: &str| {
        (
            PhoneAddressKind::LocalNetwork,
            Some(connection.to_owned()),
            url.to_owned(),
        )
    };
    let own = |url: &str| (PhoneAddressKind::Own, None, url.to_owned());
    assert_eq!(
        listed,
        [
            local("Office VPN", "http://10.8.0.2:47823/"),
            local("Wi-Fi", "http://192.168.1.20:47823/"),
            own("http://desk.example.com/"),
            own("https://quota.example.com/"),
        ]
    );
}

/// What `tailscale status --peers=false --json` prints, shortened to the parts
/// around the ones read, with a made-up network.
fn status(state: &str, names: bool) -> Vec<u8> {
    serde_json::json!({
        "Version": "1.92.3",
        "BackendState": state,
        "TailscaleIPs": ["fd7a:115c:a1e0::1", "100.101.102.103"],
        "Self": {
            "HostName": "My-Computer",
            "DNSName": "My-Computer.example.ts.net.",
            "TailscaleIPs": ["fd7a:115c:a1e0::1", "100.101.102.103"],
        },
        "MagicDNSSuffix": "example.ts.net",
        "CurrentTailnet": {
            "Name": "robin@example.test",
            "MagicDNSSuffix": "example.ts.net",
            "MagicDNSEnabled": names,
        },
        "CertDomains": null,
        "Peer": null,
    })
    .to_string()
    .into_bytes()
}

#[test]
fn tailscale_gives_a_name_and_an_address_only_while_it_is_connected() {
    let address = Some(Ipv4Addr::new(100, 101, 102, 103));
    assert_eq!(
        read_status(&status("Running", true)),
        OnTailnet {
            name: Some("my-computer.example.ts.net".to_owned()),
            address,
        }
    );
    // Without MagicDNS no phone can look the name up.
    assert_eq!(
        read_status(&status("Running", false)),
        OnTailnet {
            name: None,
            address
        }
    );
    for silent in [
        status("Stopped", true),
        b"failed to connect to local tailscaled".to_vec(),
    ] {
        assert_eq!(read_status(&silent), OnTailnet::default());
    }
}
