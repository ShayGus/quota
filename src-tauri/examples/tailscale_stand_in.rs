//! Stands in for the Tailscale program in the real-app suite, over the folder
//! `QUOTA_E2E_TAILSCALE_STATE` names. No build of Quota contains it.

#![expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test program: a broken setup must fail the journey loudly"
)]

#[expect(unreachable_pub, reason = "the host's tests compile this file too")]
#[path = "../tests/stand_in/tailscale.rs"]
mod tailscale;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let folder = PathBuf::from(std::env::var_os("QUOTA_E2E_TAILSCALE_STATE").unwrap());
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let answer = tailscale::answer(&folder, &arguments).unwrap();
    print!("{}", answer.stdout);
    eprint!("{}", answer.stderr);
    if answer.success {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
