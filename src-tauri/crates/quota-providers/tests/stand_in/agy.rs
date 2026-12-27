//! Stands in for Google's Antigravity program in the adapter's tests.
//!
//! It answers from the files a test puts in its own folder, so one program can
//! play every case. It is a real executable on every system, because what the
//! tests watch is how Quota starts, stops and reads one.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

/// How often a helper shows that it is still running.
const BEAT: Duration = Duration::from_millis(20);

fn main() -> ExitCode {
    let mut words = std::env::args();
    let program = PathBuf::from(words.next().unwrap_or_default());
    let folder = program
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_owned();
    let words: Vec<String> = words.collect();
    match words
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["--version"] => say(&folder.join("version")),
        ["usage", "--json"] => usage(&program, &folder),
        ["helper", beats] => beat(Path::new(beats)),
        _ => ExitCode::from(2),
    }
}

/// Answers a usage question the way the folder's files say.
fn usage(program: &Path, folder: &Path) -> ExitCode {
    note_run(folder);
    if folder.join("leaves-helper").exists() {
        // The helper inherits both outputs, as a tool server does.
        let helper = Command::new(program)
            .arg("helper")
            .arg(folder.join("left-behind"))
            .stdin(Stdio::null())
            .spawn();
        if helper.is_err() {
            return ExitCode::from(3);
        }
        while !folder.join("left-behind").exists() {
            std::thread::sleep(BEAT);
        }
    }
    if folder.join("takes-turns").exists() {
        append(&folder.join("turns"), "in ");
        std::thread::sleep(20 * BEAT);
        append(&folder.join("turns"), "out ");
    }
    if folder.join("never-answers").exists() {
        std::thread::sleep(Duration::from_secs(600));
    }
    let signed_in_here = home().join(".gemini/antigravity-cli/antigravity-oauth-token");
    if folder.join("needs-sign-in").exists() && !signed_in_here.exists() {
        eprintln!(
            "Error: Please sign in to view account usage. \
             Launch the CLI without arguments to sign in."
        );
        return ExitCode::FAILURE;
    }
    say(&folder.join("usage.json"))
}

/// Records what the run was given, for the test to look at.
fn note_run(folder: &Path) {
    let home = home();
    let mut entries: Vec<String> = Vec::new();
    for parent in [home.clone(), home.join(".gemini")] {
        for entry in std::fs::read_dir(&parent).into_iter().flatten().flatten() {
            entries.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    entries.sort();
    let line = format!(
        "home={} entries={} update={}\n",
        home.display(),
        entries.join(","),
        std::env::var("AGY_CLI_DISABLE_AUTO_UPDATE").unwrap_or_default(),
    );
    append(&folder.join("runs"), &line);
}

fn home() -> PathBuf {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    PathBuf::from(std::env::var(name).unwrap_or_default())
}

/// Prints a file as the program's answer.
fn say(answer: &Path) -> ExitCode {
    let Ok(text) = std::fs::read(answer) else {
        return ExitCode::FAILURE;
    };
    if std::io::stdout().write_all(&text).is_err() {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Keeps running, and lengthens a file for as long as it does.
fn beat(beats: &Path) -> ExitCode {
    for _ in 0..3000 {
        append(beats, ".");
        std::thread::sleep(BEAT);
    }
    ExitCode::SUCCESS
}

fn append(file: &Path, text: &str) {
    let opened = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file);
    if let Ok(mut opened) = opened
        && opened.write_all(text.as_bytes()).is_err()
    {
        eprintln!("the stand-in could not write its record");
    }
}
