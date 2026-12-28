//! Counting the logs the person listed.

use std::collections::HashMap;

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp, ToSpan};
use quota_contracts::tokens::TokenFolderState;
use quota_core::ports::{FileMark, LogFolder, RepositoryError, TokenRecord};
use quota_domain::tokens::TokenLogSource;
use quota_providers::token_logs::places::wsl;
use quota_providers::token_logs::{self, LogError, LogFile};

use super::{TokenService, local_day};

/// How many days back a log is counted. A day's total is settled once it is
/// older, and stays when the tool deletes the log.
const COUNTED_DAYS: i64 = 90;

/// The stretch of time one look covers.
#[derive(Clone, Copy)]
struct Reach {
    first_day: Date,
    since: Timestamp,
}

impl TokenService {
    /// Looks at every listed folder once.
    pub(super) async fn count_logs(&self) {
        let _counting = self.counting.lock().await;
        if self.paused().await {
            return;
        }
        let settings = match self.log_settings().await {
            Ok(settings) if settings.enabled => settings,
            Ok(_) => return,
            Err(error) => return note(&error),
        };
        let now = self.parts.clock.now();
        // One day earlier than the first counted, whichever way the time zone
        // leans; a record is then kept by the day it falls on.
        let reach = Reach {
            first_day: self
                .today()
                .checked_sub(COUNTED_DAYS.days())
                .unwrap_or(Date::MIN),
            since: now
                .checked_sub(SignedDuration::from_hours(24 * (COUNTED_DAYS + 1)))
                .unwrap_or(now),
        };
        let running = wsl::running().await;
        let mut states = HashMap::new();
        for source in TokenLogSource::ALL {
            let folders = settings.folders.iter().filter(|one| one.source == source);
            for folder in folders {
                let state = if wsl::is_awake(&folder.path, &running) {
                    match self.count_folder(folder, reach).await {
                        Ok(Some(state)) => state,
                        Ok(None) => return,
                        Err(error) => return note(&error),
                    }
                } else {
                    TokenFolderState::WslStopped
                };
                states.insert((source, folder.path.clone()), state);
            }
            let total = self.parts.repository.total_days(source, reach.first_day);
            if let Err(error) = total.await {
                return note(&error);
            }
        }
        let mut looked = self.looked.write().await;
        looked.folders = states;
        looked.logs_at = Some(now);
    }

    /// Counts what one folder gained, or `None` when the person stopped it.
    async fn count_folder(
        &self,
        folder: &LogFolder,
        reach: Reach,
    ) -> Result<Option<TokenFolderState>, RepositoryError> {
        let source = folder.source;
        let files = match token_logs::files(source, &folder.path).await {
            Ok(files) => files,
            Err(LogError::Missing) => return Ok(Some(TokenFolderState::Missing)),
            Err(LogError::Unreadable) => return Ok(Some(TokenFolderState::Unreadable)),
        };
        let marks = self.parts.repository.file_marks(source).await?;
        let mut state = TokenFolderState::Read;
        for file in files {
            let mark = marks.get(&file.key);
            let unchanged = mark
                .is_some_and(|mark| mark.size == file.size && mark.modified_ms == file.modified_ms);
            if unchanged || file.modified_ms < reach.since.as_millisecond() {
                continue;
            }
            if !self.still_reads(folder).await {
                return Ok(None);
            }
            let from = mark.map_or(0, |mark| mark.offset);
            let Ok(read) = token_logs::read(source, &file, from, reach.since).await else {
                state = TokenFolderState::Unreadable;
                continue;
            };
            let _change = self.settings.lock().await;
            if !self.still_reads(folder).await {
                return Ok(None);
            }
            self.keep(source, &file, read, reach.first_day).await?;
        }
        Ok(Some(state))
    }

    async fn keep(
        &self,
        source: TokenLogSource,
        file: &LogFile,
        read: token_logs::LogRead,
        first_day: Date,
    ) -> Result<(), RepositoryError> {
        let records: Vec<TokenRecord> = read
            .records
            .into_iter()
            .map(|record| TokenRecord {
                key: record.key,
                day: local_day(record.at),
                model: record.model,
                counts: record.counts,
            })
            .filter(|record| record.day >= first_day)
            .collect();
        let mark = FileMark {
            size: file.size,
            modified_ms: file.modified_ms,
            offset: read.offset,
        };
        self.parts
            .repository
            .add_records(source, &records, &file.key, mark)
            .await
    }
}

fn note(error: &RepositoryError) {
    tracing::warn!(owner = %error.owner, "token counts could not be saved");
}
