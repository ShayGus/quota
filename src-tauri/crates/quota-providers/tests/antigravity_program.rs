//! Antigravity's adapter running a real program: a stand-in for Google's.
#![cfg(feature = "test-fixtures")]
#![expect(
    clippy::tests_outside_test_module,
    reason = "an integration test binary holds nothing but tests"
)]
#![expect(
    clippy::expect_used,
    reason = "a test folder that cannot be prepared must fail loudly"
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use quota_core::ports::{
    ClientProblem, ConnectionBinding, FetchOutcome, ProviderAdapter, ProviderError, ReadContext,
};
use quota_domain::ids::{ConnectionAttemptId, ConnectionId};
use quota_domain::polling::PollingStrategy;
use quota_domain::provider::ProviderId;
use quota_providers::antigravity_within;
use tempfile::TempDir;

const REPORT: &str = include_str!("fixtures/antigravity_weekly_only.json");

/// Long enough for a debug program on a busy runner.
const PATIENT: Duration = Duration::from_secs(20);

/// The limit for a program that never answers. A cold start in Windows, checked
/// by its virus scanner, has to fit in it.
const SLOW: Duration = Duration::from_secs(8);

/// Several times a helper's beat.
const BEATS: Duration = Duration::from_millis(400);

/// One computer: a folder with the program, and a person's home.
struct Computer {
    root: TempDir,
}

impl Computer {
    /// A computer with a current, signed-in program.
    fn new() -> Self {
        // Beside the built stand-in, so a hard link can name it. A copy would
        // be a freshly written program, which Linux can refuse to start while
        // another test's process still holds it open.
        let root = TempDir::new_in(env!("CARGO_TARGET_TMPDIR")).expect("a test folder");
        let computer = Self { root };
        std::fs::create_dir_all(computer.home().join(".gemini")).expect("a home");
        std::fs::create_dir(computer.tools()).expect("a program folder");
        std::fs::hard_link(env!("CARGO_BIN_EXE_agy-stand-in"), computer.program())
            .expect("a program");
        computer
            .with("version", "1.5.22\n")
            .with("usage.json", REPORT)
    }

    /// Puts one of the files the stand-in answers from beside it.
    fn with(self, file: &str, text: &str) -> Self {
        std::fs::write(self.tools().join(file), text).expect("a stand-in answer");
        self
    }

    fn tools(&self) -> PathBuf {
        self.root.path().join("tools")
    }

    fn home(&self) -> PathBuf {
        self.root.path().join("home")
    }

    fn program(&self) -> PathBuf {
        let name = if cfg!(windows) { "agy.exe" } else { "agy" };
        self.tools().join(name)
    }

    fn adapter(&self, limit: Duration) -> Arc<dyn ProviderAdapter> {
        let (tools, home) = (self.tools(), self.home());
        antigravity_within(
            &move |name| {
                let folder = match name {
                    "PATH" => &tools,
                    "HOME" | "USERPROFILE" => &home,
                    _ => return None,
                };
                Some(folder.to_string_lossy().into_owned())
            },
            limit,
        )
    }

    async fn read(&self, limit: Duration) -> Result<FetchOutcome, ProviderError> {
        let context = ReadContext {
            attempt_id: ConnectionAttemptId::generate(),
            deadline: None,
        };
        self.adapter(limit).read_quota(&binding(), context).await
    }

    /// What each usage run was given, one line per run.
    fn runs(&self) -> Vec<String> {
        std::fs::read_to_string(self.tools().join("runs"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

fn binding() -> ConnectionBinding {
    ConnectionBinding {
        connection_id: ConnectionId::generate(),
        generation: 1,
        provider_id: ProviderId::Antigravity,
        principal_id: None,
        workspace_id: None,
        entitlement_id: None,
        profile_label: None,
    }
}

const fn problem(problem: ClientProblem) -> ProviderError {
    ProviderError::Client {
        program: "agy",
        problem,
    }
}

/// Whether the helper writing to `beats` is still running.
async fn beats_on(beats: &Path) -> bool {
    let length = || std::fs::metadata(beats).map_or(0, |file| file.len());
    let before = length();
    tokio::time::sleep(BEATS).await;
    length() > before
}

/// A helper the test starts itself, ended with the test.
struct Unrelated(std::process::Child);

impl Unrelated {
    fn start(computer: &Computer) -> (Self, PathBuf) {
        let beats = computer.tools().join("unrelated");
        let child = Command::new(computer.program())
            .arg("helper")
            .arg(&beats)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .expect("an unrelated helper");
        (Self(child), beats)
    }
}

impl Drop for Unrelated {
    fn drop(&mut self) {
        if self.0.kill().is_ok() && self.0.wait().is_err() {
            eprintln!("the unrelated helper was not reaped");
        }
    }
}

/// The accepted plan: the run gets an empty home, with the marker only when the
/// person's home has one, and no updates. The home is gone afterwards.
#[tokio::test]
async fn a_run_gets_an_empty_home_that_is_removed() {
    for (marker, entries) in [(false, ""), (true, ".gemini,antigravity-unified-session")] {
        let computer = Computer::new();
        std::fs::write(computer.home().join(".gemini").join("mcp.json"), "{}")
            .expect("a setting of the person's");
        if marker {
            let file = computer.home().join(".gemini/antigravity-unified-session");
            std::fs::write(file, "the person's own").expect("a marker");
        }
        let outcome = computer.read(PATIENT).await.expect("a reading");
        assert_eq!(outcome.read().map(|read| read.windows.len()), Some(1));
        let runs = computer.runs();
        let [run] = runs.as_slice() else {
            panic!("one run: {runs:?}");
        };
        let (home, given) = run
            .strip_prefix("home=")
            .and_then(|run| run.split_once(" entries="))
            .expect("a recorded run");
        assert_eq!(given, format!("{entries} update=true"));
        assert_ne!(Path::new(home), computer.home());
        assert!(!Path::new(home).exists(), "{home} was left behind");
    }
}

/// The accepted plan: a sign-in kept only as a file is used by running in the
/// person's home, and the file stays as it was.
#[tokio::test]
async fn a_sign_in_kept_as_a_file_is_used_in_the_persons_home() {
    let computer = Computer::new().with("needs-sign-in", "");
    let folder = computer.home().join(".gemini/antigravity-cli");
    std::fs::create_dir(&folder).expect("the program's folder");
    let file = folder.join("antigravity-oauth-token");
    std::fs::write(&file, "the program's own").expect("a sign-in file");
    let outcome = computer.read(PATIENT).await.expect("a reading");
    assert_eq!(outcome.read().map(|read| read.windows.len()), Some(1));
    let last = computer.runs().pop().expect("a recorded run");
    assert!(
        last.starts_with(&format!("home={} ", computer.home().display())),
        "{last}"
    );
    let kept = std::fs::read_to_string(&file).expect("the sign-in file");
    assert_eq!(kept, "the program's own");
}

/// The accepted plan: missing, too old, signed out and an unknown form are told
/// apart, and a program that is too old is never asked for usage, which it
/// would take for a prompt.
#[tokio::test]
async fn each_failure_of_the_program_is_its_own() {
    let missing = Computer::new();
    std::fs::remove_file(missing.program()).expect("the program is removed");
    assert_eq!(
        missing.read(PATIENT).await,
        Err(problem(ClientProblem::Missing))
    );

    let old = Computer::new().with("version", "1.5.21\n");
    assert_eq!(
        old.read(PATIENT).await,
        Err(problem(ClientProblem::Outdated))
    );
    assert_eq!(old.runs(), [] as [String; 0]);

    let signed_out = Computer::new().with("needs-sign-in", "");
    assert_eq!(
        signed_out.read(PATIENT).await,
        Err(problem(ClientProblem::SignedOut))
    );

    let changed = Computer::new().with("usage.json", "Weekly limit: 92% left");
    let refused = changed.read(PATIENT).await;
    assert!(
        matches!(refused, Err(ProviderError::UnsupportedSchema { .. })),
        "{refused:?}"
    );
}

/// The accepted plan: a slow program is stopped at the time limit.
#[tokio::test]
async fn a_slow_program_is_stopped_with_its_helper() {
    let computer = Computer::new()
        .with("never-answers", "")
        .with("leaves-helper", "");
    assert_eq!(
        computer.read(SLOW).await,
        Err(problem(ClientProblem::TimedOut))
    );
    let helper = computer.tools().join("left-behind");
    assert!(helper.exists(), "the helper never started");
    assert!(!beats_on(&helper).await);
}

/// The accepted plan: after a run every process it started is ended, and no
/// other. The helper holds the outputs open, so waiting for them would hang.
#[tokio::test]
async fn a_process_left_behind_is_ended_and_no_other() {
    let computer = Computer::new().with("leaves-helper", "");
    let (_unrelated, beats) = Unrelated::start(&computer);
    let outcome = computer.read(PATIENT).await.expect("a reading");
    assert_eq!(outcome.read().map(|read| read.windows.len()), Some(1));
    assert!(computer.tools().join("left-behind").exists());
    assert!(!beats_on(&computer.tools().join("left-behind")).await);
    assert!(beats_on(&beats).await, "an unrelated process was ended");
}

/// The accepted plan: cancelling a read ends its processes too.
#[tokio::test]
async fn a_dropped_read_ends_its_processes() {
    let computer = Computer::new()
        .with("never-answers", "")
        .with("leaves-helper", "");
    let helper = computer.tools().join("left-behind");
    let started = async {
        while !helper.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::select! {
        early = computer.read(PATIENT) => panic!("the read ended: {early:?}"),
        () = started => {}
    }
    assert!(!beats_on(&helper).await);
}

/// The accepted plan: a reading every 15 minutes, every 30 with the battery
/// saver on.
#[test]
fn the_program_runs_every_fifteen_minutes_or_thirty_to_save_battery() {
    let policy = Computer::new().adapter(PATIENT).policy();
    let PollingStrategy::FixedInterval(interval) = policy.strategy else {
        panic!("a fixed interval: {:?}", policy.strategy);
    };
    assert_eq!(interval.visible_seconds, 15 * 60);
    assert_eq!(interval.background_seconds, 15 * 60);
    assert_eq!(interval.battery_saver_seconds, 30 * 60);
}

/// The accepted plan: one run at a time.
#[tokio::test]
async fn two_reads_never_overlap() {
    let computer = Computer::new().with("takes-turns", "");
    let adapter = computer.adapter(PATIENT);
    let read = || {
        let context = ReadContext {
            attempt_id: ConnectionAttemptId::generate(),
            deadline: None,
        };
        let adapter = Arc::clone(&adapter);
        async move { adapter.read_quota(&binding(), context).await }
    };
    let (first, second) = tokio::join!(read(), read());
    assert!(first.is_ok() && second.is_ok(), "{first:?} {second:?}");
    let turns = std::fs::read_to_string(computer.tools().join("turns")).expect("turns");
    assert_eq!(turns, "in out in out ");
}

/// The accepted plan: Google's real program, signed out, says so to Quota and
/// opens nothing. It sees a scratch home, never the person's.
#[tokio::test]
#[ignore = "runs Google's own program, which the computer must have"]
async fn the_real_program_reports_signed_out() {
    let person = TempDir::new().expect("a home nobody is signed in from");
    let adapter = antigravity_within(
        &|name| match name {
            "HOME" | "USERPROFILE" => Some(person.path().to_string_lossy().into_owned()),
            _ => std::env::var(name).ok(),
        },
        PATIENT,
    );
    let context = ReadContext {
        attempt_id: ConnectionAttemptId::generate(),
        deadline: None,
    };
    let started = std::time::Instant::now();
    let answer = adapter.read_quota(&binding(), context).await;
    println!("answered after {:?}: {answer:?}", started.elapsed());
    assert_eq!(answer, Err(problem(ClientProblem::SignedOut)));
}
