//! Intent, from the request behind this change: the person picks this
//! computer's local network address, its Tailscale name or its Tailscale
//! address, and the QR code holds that with the port.

use std::net::Ipv4Addr;

use super::{OnTailnet, read_status};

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
