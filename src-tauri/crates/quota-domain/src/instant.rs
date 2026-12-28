//! The date text Quota already has on disk.
//!
//! `jiff` drops the trailing zeros of a fraction, so it writes `.12` where Quota has
//! always written `.120`. Two kinds of saved text depend on the older form: the balance
//! ledger, and the hash that keeps a log record from being counted twice. A changed hash
//! would count old records again.

use jiff::Timestamp;
use jiff::civil::date;
use jiff::fmt::temporal::Pieces;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Reads RFC 3339 text.
///
/// A date in the last two days of the year 9999, which some services send for "never",
/// lies past the last instant `jiff` holds, so it becomes that last instant.
#[must_use]
pub fn parse(text: &str) -> Option<Timestamp> {
    text.parse().ok().or_else(|| {
        let pieces = Pieces::parse(text).ok()?;
        (pieces.date() >= date(9999, 12, 30) && pieces.offset().is_some()).then_some(Timestamp::MAX)
    })
}

/// An instant with a `+00:00` offset and a fraction of no, three, six or nine digits,
/// whichever is the shortest that loses nothing.
#[must_use]
pub fn offset_text(at: Timestamp) -> String {
    let text = zulu_text(at);
    format!("{}+00:00", text.trim_end_matches('Z'))
}

/// The same text ending in `Z`.
fn zulu_text(at: Timestamp) -> String {
    let nanoseconds = at.subsec_nanosecond();
    let digits = if nanoseconds == 0 {
        0
    } else if nanoseconds % 1_000_000 == 0 {
        3
    } else if nanoseconds % 1_000 == 0 {
        6
    } else {
        9
    };
    format!("{at:.digits$}")
}

/// An instant kept inside saved JSON, written with [`offset_text`]'s fraction and a `Z`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SavedInstant(Timestamp);

impl SavedInstant {
    /// The instant itself.
    #[must_use]
    pub const fn get(self) -> Timestamp {
        self.0
    }
}

impl From<Timestamp> for SavedInstant {
    fn from(at: Timestamp) -> Self {
        Self(at)
    }
}

impl Serialize for SavedInstant {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&zulu_text(self.0))
    }
}

impl<'de> Deserialize<'de> for SavedInstant {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        parse(&text)
            .map(Self)
            .ok_or_else(|| D::Error::custom("an instant is not RFC 3339 text"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fraction_keeps_the_width_already_on_disk() {
        for (nanoseconds, expected) in [
            (0, "2026-09-21T14:13:20"),
            (120_000_000, "2026-09-21T14:13:20.120"),
            (120_500_000, "2026-09-21T14:13:20.120500"),
            (120_500_010, "2026-09-21T14:13:20.120500010"),
        ] {
            let at = Timestamp::new(1_790_000_000, nanoseconds).unwrap();
            let saved = serde_json::to_string(&SavedInstant(at)).unwrap();
            assert_eq!(saved, format!("\"{expected}Z\""));
            let read: SavedInstant = serde_json::from_str(&saved).unwrap();
            assert_eq!(read.get(), at);
            assert_eq!(offset_text(at), format!("{expected}+00:00"));
        }
    }

    #[test]
    fn a_never_date_is_read_as_the_last_instant() {
        assert_eq!(parse("9999-12-31T23:59:59Z"), Some(Timestamp::MAX));
        assert_eq!(parse("9999-12-31T23:59:59"), None);
        assert_eq!(parse("never"), None);
    }
}
