//! Reading a log of one JSON object a line, from where the last read ended.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use super::{LogError, LogRead, LogRecord};

/// Reads every whole line from `from` on. A line still being written is left
/// for the next read, and a file that was rewritten is read from its start.
pub(super) fn read(
    path: &Path,
    from: u64,
    mut records: impl FnMut(&str, &mut Vec<LogRecord>),
) -> Result<LogRead, LogError> {
    let unreadable = |_| LogError::Unreadable;
    let mut file = File::open(path).map_err(unreadable)?;
    let mut offset = if starts_a_line(&mut file, from) {
        from
    } else {
        0
    };
    file.seek(SeekFrom::Start(offset)).map_err(unreadable)?;
    let mut reader = BufReader::with_capacity(1 << 16, file);
    let mut found = Vec::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        let length = reader.read_until(b'\n', &mut line).map_err(unreadable)?;
        if line.last() != Some(&b'\n') {
            return Ok(LogRead {
                records: found,
                offset,
            });
        }
        offset += length as u64;
        if let Ok(text) = std::str::from_utf8(&line) {
            records(text, &mut found);
        }
    }
}

/// Whether `offset` is just after a line's end, as an earlier read left it.
fn starts_a_line(file: &mut File, offset: u64) -> bool {
    let Some(before) = offset.checked_sub(1) else {
        return true;
    };
    let mut byte = [0];
    file.seek(SeekFrom::Start(before)).is_ok()
        && file.read_exact(&mut byte).is_ok()
        && byte == *b"\n"
}
