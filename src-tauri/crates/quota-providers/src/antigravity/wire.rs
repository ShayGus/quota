//! The form of the report `agy usage --json` prints.
//!
//! Only the fields a limit needs are named. The others, such as descriptions
//! written for people, are ignored.

use quota_core::ports::{ClientProblem, ProviderError};
use serde::Deserialize;

use crate::decode::{Numberish, null_as_default};

use super::problem;
use super::run::Finished;

/// The status of a report that worked.
const SUCCESS: &str = "SUCCESS";

/// The whole answer.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Report {
    status: Option<String>,
    command: Option<Command>,
}

#[derive(Clone, Debug, Deserialize)]
struct Command {
    data: Option<Usage>,
}

#[derive(Clone, Debug, Deserialize)]
struct Usage {
    #[serde(default, deserialize_with = "null_as_default")]
    groups: Vec<Group>,
}

/// The models that share one allowance, such as "Gemini Models".
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Group {
    /// Google's name for the group.
    pub(crate) name: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub(crate) buckets: Vec<Bucket>,
}

/// One limit of a group.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Bucket {
    /// Google's identifier for the limit, such as `gemini-weekly`.
    pub(crate) id: Option<String>,
    /// The period: `5h` or `weekly`.
    pub(crate) window: Option<String>,
    /// The share left, from 0 to 1.
    pub(crate) remaining_fraction: Option<Numberish>,
    /// When the limit resets.
    pub(crate) reset_time: Option<Numberish>,
}

impl Report {
    /// Reads what a finished run printed.
    pub(super) fn read(finished: &Finished) -> Result<Self, ProviderError> {
        if !finished.success {
            return Err(refused(finished));
        }
        let report: Self = serde_json::from_slice(&finished.output).map_err(|_| unknown_form())?;
        if report.status.as_deref().is_some_and(|it| it != SUCCESS) {
            return Err(refused(finished));
        }
        Ok(report)
    }

    /// The groups the report carries.
    pub(crate) fn groups(&self) -> &[Group] {
        self.command
            .as_ref()
            .and_then(|command| command.data.as_ref())
            .map_or(&[], |usage| &usage.groups)
    }
}

/// The failure for a report Quota does not recognise.
pub(super) fn unknown_form() -> ProviderError {
    ProviderError::UnsupportedSchema {
        detail: "the payload did not match the supported Antigravity usage shape".to_owned(),
    }
}

/// Why the program gave no report. It has no code for being signed out, only
/// the sentence "Please sign in to view account usage".
fn refused(finished: &Finished) -> ProviderError {
    let said = [&finished.errors, &finished.output]
        .map(|bytes| String::from_utf8_lossy(bytes).to_lowercase());
    if said.iter().any(|text| text.contains("sign in")) {
        return problem(ClientProblem::SignedOut);
    }
    ProviderError::Transient {
        detail: "Antigravity's program reported a failure".to_owned(),
    }
}
