//! What the token settings may hold.

use std::path::{Component, PathBuf};

use quota_contracts::CommandError;
use quota_contracts::tokens::{TokenFolder, TokenLogChoices};
use quota_core::ports::{LogFolder, TokenLogSettings};
use quota_domain::tokens::TokenLogSource;

use super::invalid;

const MAX_FOLDERS: usize = 40;
const MAX_PATH: usize = 1024;

pub(super) fn shown(folder: &LogFolder) -> TokenFolder {
    TokenFolder {
        source: folder.source,
        path: folder.path.to_string_lossy().into_owned(),
    }
}

/// Checks each folder the person listed. One that is not there yet is kept.
pub(super) fn validated(choices: TokenLogChoices) -> Result<TokenLogSettings, CommandError> {
    let mut folders: Vec<LogFolder> = Vec::new();
    for listed in choices.folders {
        let path = PathBuf::from(listed.path.trim());
        let plain = path.is_absolute()
            && listed.path.len() <= MAX_PATH
            && !path.components().any(|part| part == Component::ParentDir);
        if !plain {
            return Err(invalid("folders", "Use the folder's whole path."));
        }
        let folder = LogFolder {
            source: listed.source,
            path,
        };
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    if folders.len() > MAX_FOLDERS {
        return Err(invalid("folders", "List at most 40 folders."));
    }
    Ok(TokenLogSettings {
        enabled: choices.enabled,
        folders,
    })
}

/// The folders found that are not listed.
pub(super) fn suggestions(
    found: Vec<(TokenLogSource, PathBuf)>,
    listed: &[LogFolder],
) -> Vec<TokenFolder> {
    found
        .into_iter()
        .map(|(source, path)| LogFolder { source, path })
        .filter(|folder| !listed.contains(folder))
        .map(|folder| shown(&folder))
        .collect()
}
