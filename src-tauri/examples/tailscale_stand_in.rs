//! Stands in for Tailscale's program in the real-app suite.
//!
//! It answers every call with the `status.json` beside it, and notes the call
//! in `calls.txt` there.

use std::io::Write as _;
use std::process::ExitCode;

fn main() -> ExitCode {
    match answer() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // A journey reads what is missing here, not a debug build's trace.
            drop(writeln!(std::io::stderr(), "{error}"));
            ExitCode::FAILURE
        }
    }
}

fn answer() -> std::io::Result<()> {
    let program = std::env::current_exe()?;
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let mut calls = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(program.with_file_name("calls.txt"))?;
    writeln!(calls, "{}", arguments.join(" "))?;
    let status = std::fs::read(program.with_file_name("status.json"))?;
    std::io::stdout().write_all(&status)
}
