//! What Tailscale's program answers, kept in a folder a test can read.
//!
//! It copies the four calls Quota makes and what each does to Serve's list,
//! after Tailscale 1.104.7: setting an entry replaces whatever used that
//! address, and removing one leaves every other alone. The folder holds:
//!
//! - `status.json`: what `tailscale status` answers.
//! - `serve.json`: Serve's list, as `tailscale serve status --json` prints it.
//! - `refuse.txt`: when present, why every change is refused.
//! - `make-public`: when present, Funnel publishes each entry as it is set.
//! - `calls.txt`: every call, one a line.

use std::fs;
use std::io::Write as _;
use std::path::Path;

use serde_json::{Map, Value, json};

/// One finished call.
pub struct Answer {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Carries out one call of the program.
pub fn answer(folder: &Path, arguments: &[String]) -> std::io::Result<Answer> {
    let line = arguments.join(" ");
    let mut calls = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join("calls.txt"))?;
    writeln!(calls, "{line}")?;
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["status", "--peers=false", "--json"] => {
            Ok(said(fs::read_to_string(folder.join("status.json"))?))
        }
        ["serve", "status", "--json"] => Ok(said(held(folder)?.to_string())),
        ["serve", "--bg", https, target] => change(folder, https, |list, port, address| {
            entry(list, "TCP").insert(port.to_owned(), json!({ "HTTPS": true }));
            entry(list, "Web").insert(
                address.to_owned(),
                json!({ "Handlers": { "/": { "Proxy": target } } }),
            );
            let funnel = entry(list, "AllowFunnel");
            funnel.remove(address);
            if folder.join("make-public").exists() {
                funnel.insert(address.to_owned(), json!(true));
            }
        }),
        ["serve", https, "--set-path=/", "off"] => change(folder, https, |list, port, address| {
            let web = entry(list, "Web");
            let emptied = web
                .get_mut(address)
                .and_then(|site| site.get_mut("Handlers"))
                .and_then(Value::as_object_mut)
                .is_some_and(|handlers| {
                    handlers.remove("/");
                    handlers.is_empty()
                });
            if emptied {
                web.remove(address);
                entry(list, "TCP").remove(port);
                entry(list, "AllowFunnel").remove(address);
            }
        }),
        _ => Ok(Answer {
            success: false,
            stdout: String::new(),
            stderr: format!("the stand-in does not know: {line}"),
        }),
    }
}

fn change(
    folder: &Path,
    https: &str,
    edit: impl FnOnce(&mut Map<String, Value>, &str, &str),
) -> std::io::Result<Answer> {
    if let Ok(reason) = fs::read_to_string(folder.join("refuse.txt")) {
        return Ok(Answer {
            success: false,
            stdout: String::new(),
            stderr: reason,
        });
    }
    let status: Value = serde_json::from_str(&fs::read_to_string(folder.join("status.json"))?)?;
    let name = status["Self"]["DNSName"].as_str().unwrap_or_default();
    let port = https.trim_start_matches("--https=");
    let address = format!("{}:{port}", name.trim_end_matches('.'));
    let mut list = held(folder)?;
    if let Some(list) = list.as_object_mut() {
        edit(list, port, &address);
        // Tailscale leaves an emptied part of the list out.
        list.retain(|_, part| part.as_object().is_none_or(|part| !part.is_empty()));
    }
    fs::write(folder.join("serve.json"), list.to_string())?;
    Ok(said(String::new()))
}

/// Serve's list as it is now.
pub fn held(folder: &Path) -> std::io::Result<Value> {
    match fs::read_to_string(folder.join("serve.json")) {
        Ok(list) => Ok(serde_json::from_str(&list)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(error) => Err(error),
    }
}

fn entry<'list>(list: &'list mut Map<String, Value>, part: &str) -> &'list mut Map<String, Value> {
    let part = list.entry(part).or_insert_with(|| json!({}));
    if !part.is_object() {
        *part = json!({});
    }
    part.as_object_mut().unwrap()
}

fn said(stdout: String) -> Answer {
    Answer {
        success: true,
        stdout,
        stderr: String::new(),
    }
}
