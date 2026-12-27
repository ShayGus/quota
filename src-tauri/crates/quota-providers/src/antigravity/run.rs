//! One run of Antigravity's program, and the end of everything it started.
//!
//! The program can leave tool servers running after it answers. Each run gets a
//! process group of its own, or a job object in Windows, which is ended when
//! the program exits, when the time limit passes, or when the read is dropped.
//! Nothing outside that group is touched.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use quota_core::ports::{ClientProblem, ProviderError};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;
use tokio::time::{Instant, timeout, timeout_at};

use super::home::Home;
use super::problem;

/// The most that is kept of each output. A report is a few kilobytes.
const OUTPUT_LIMIT: u64 = 1024 * 1024;

/// How long a program that ran out of time gets to stop by itself, so it is not
/// cut off while saving its own sign-in.
#[cfg(unix)]
const GRACE: Duration = Duration::from_secs(2);

/// How long the outputs and the ended processes are waited for afterwards.
const SETTLE: Duration = Duration::from_secs(2);

/// What a finished run said.
#[derive(Debug)]
pub(super) struct Finished {
    pub(super) success: bool,
    pub(super) output: Vec<u8>,
    pub(super) errors: Vec<u8>,
}

/// Every process of one run.
#[derive(Debug)]
struct Tree {
    child: Box<dyn ChildWrapper>,
    /// Whether the group was ended. Its number can belong to another program
    /// afterwards, so it is never ended twice.
    ended: bool,
}

impl Tree {
    fn end(&mut self) {
        if self.ended {
            return;
        }
        self.ended = true;
        // An empty group is the ordinary case and reports an error.
        if self.child.start_kill().is_err() {
            tracing::trace!("the run left no process behind");
        }
    }

    /// Asks the program to stop, and gives it a moment to.
    #[cfg(unix)]
    async fn ask_to_stop(&mut self) {
        const SIGTERM: i32 = 15;
        if self.child.signal(SIGTERM).is_ok()
            && timeout(GRACE, self.child.inner_mut().wait()).await.is_err()
        {
            tracing::warn!("Antigravity's program did not stop when asked");
        }
    }

    /// Waits until the ended processes are gone, so their files can be removed.
    async fn settle(&mut self) {
        if timeout(SETTLE, self.child.wait()).await.is_err() {
            tracing::warn!("a process of Antigravity's program is still stopping");
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        self.end();
    }
}

/// Runs the program once and ends whatever it leaves running.
pub(super) async fn run(
    program: &Path,
    arguments: &[&str],
    home: Home<'_>,
    limit: Instant,
) -> Result<Finished, ProviderError> {
    let mut tree = Tree {
        child: command(program, arguments, home)
            .spawn()
            .map_err(|error| not_started(&error))?,
        ended: false,
    };
    let stdout = tree.child.stdout().take();
    let stderr = tree.child.stderr().take();
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let status = {
        let mut reading = std::pin::pin!(async {
            tokio::join!(keep(stdout, &mut output), keep(stderr, &mut errors))
        });
        let mut read = false;
        // Only the program itself is waited for. A process it leaves behind can
        // hold the outputs open for as long as it lives.
        let exited = timeout_at(limit, async {
            let mut exit = tree.child.inner_mut().wait();
            loop {
                tokio::select! {
                    status = &mut exit => break status,
                    _ = &mut reading, if !read => read = true,
                }
            }
        })
        .await;
        #[cfg(unix)]
        if exited.is_err() {
            tree.ask_to_stop().await;
        }
        tree.end();
        tree.settle().await;
        if !read && timeout(SETTLE, &mut reading).await.is_err() {
            tracing::warn!("an output of Antigravity's program stayed open");
        }
        exited
    };
    let status = status
        .map_err(|_| problem(ClientProblem::TimedOut))?
        .map_err(|_| ProviderError::Transient {
            detail: "Antigravity's program could not be waited for".to_owned(),
        })?;
    Ok(Finished {
        success: status.success(),
        output,
        errors,
    })
}

fn command(program: &Path, arguments: &[&str], home: Home<'_>) -> CommandWrap {
    let mut command = Command::new(program);
    command
        .args(arguments)
        .current_dir(home.folder())
        // An update replaces the program the person chose to install.
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command.envs(home.variables());
    let mut command = CommandWrap::from(command);
    command.wrap(KillOnDrop);
    #[cfg(unix)]
    command.wrap(process_wrap::tokio::ProcessGroup::leader());
    #[cfg(windows)]
    command
        .wrap(process_wrap::tokio::CreationFlags(
            windows::Win32::System::Threading::CREATE_NO_WINDOW,
        ))
        .wrap(process_wrap::tokio::JobObject);
    command
}

/// The failure for a program that did not start.
fn not_started(error: &std::io::Error) -> ProviderError {
    if error.kind() == std::io::ErrorKind::NotFound {
        return problem(ClientProblem::Missing);
    }
    ProviderError::Transient {
        detail: "Antigravity's program could not be started".to_owned(),
    }
}

/// Reads one output to its end or its limit, whichever comes first.
async fn keep(output: Option<impl AsyncRead + Unpin>, kept: &mut Vec<u8>) {
    if let Some(output) = output
        && output.take(OUTPUT_LIMIT).read_to_end(kept).await.is_err()
    {
        tracing::warn!("an output of Antigravity's program could not be read");
    }
}
