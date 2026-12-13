//! What the decider wrote to its log while it decided a line: autobrr records why each
//! filter refused a line, and that it could not read one, only in its debug log, as one
//! JSON object a line. The decider logs at debug into its configuration directory, which
//! the adapter mounts; it holds no real key, so nothing secret is in what it writes.

use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};
use serde::Deserialize;

/// The directory the decider logs into, beneath its configuration directory.
pub const DIRECTORY: &str = "log";

/// The file it logs into.
pub const FILE: &str = "autobrr.log";

/// What autobrr says of a line no pattern of its tracker's reads.
const NOT_MATCHED: &str = "line did not match expected regex pattern";

/// What autobrr says of a line a pattern read but whose parts it could not take.
const NOT_EXTRACTED: &str = "error parsing extract for line";

/// What autobrr says of an announce whose release it could not make from its parts.
const NOT_MADE: &str = "announce: could not parse announce for release";

/// What autobrr says of a filter that refused a release.
const REJECTED: &str = "filter rejected release";

/// What autobrr says of a filter that caught a release.
const MATCHED: &str = "filter matched!";

/// What autobrr says where no enabled filter holds the release's indexer.
const NO_FILTERS: &str = "no active filters found for indexer";

/// What autobrr says where the release's indexer is disabled.
const DISABLED: &str = "indexer disabled, skipping announce";

/// One thing the decider recorded of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// It could not read the line.
    Unparsed,
    /// `filter` refused the release, saying `why`.
    Rejected {
        /// The filter.
        filter: String,
        /// Why, in autobrr's words.
        why: String,
    },
    /// `filter` caught the release.
    Matched {
        /// The filter.
        filter: String,
    },
    /// No enabled filter holds the release's indexer.
    NoFilters,
    /// The release's indexer is disabled.
    Disabled,
}

#[derive(Deserialize)]
struct Entry {
    #[serde(default)]
    message: String,
    #[serde(default)]
    filter: Option<String>,
    #[serde(default)]
    rejections: Option<serde_json::Value>,
}

/// Everything `written` records of a line, in the order it was written; a line of the log
/// that is not an object autobrr writes is passed over.
#[must_use]
pub fn seen(written: &str) -> Vec<Seen> {
    written
        .lines()
        .filter_map(|line| serde_json::from_str::<Entry>(line).ok())
        .filter_map(|entry| match entry.message.as_str() {
            NOT_MATCHED | NOT_EXTRACTED | NOT_MADE => Some(Seen::Unparsed),
            REJECTED => Some(Seen::Rejected {
                filter: entry.filter?,
                why: said(entry.rejections.as_ref()),
            }),
            MATCHED => Some(Seen::Matched {
                filter: entry.filter?,
            }),
            NO_FILTERS => Some(Seen::NoFilters),
            DISABLED => Some(Seen::Disabled),
            _ => None,
        })
        .collect()
}

/// Rejections autobrr wrote, as one string or a list of them, as one sentence.
fn said(rejections: Option<&serde_json::Value>) -> String {
    match rejections {
        Some(serde_json::Value::String(said)) => said.clone(),
        Some(serde_json::Value::Array(said)) => said
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect::<Vec<_>>()
            .join("; "),
        _ => String::new(),
    }
}

/// The decider's log, in the directory the adapter mounts its configuration at.
#[derive(Debug, Clone)]
pub struct Log {
    directory: Shared,
}

impl Log {
    /// The log the decider whose configuration directory is `directory` writes.
    #[must_use]
    pub fn in_directory(directory: &Shared) -> Self {
        let directory = SharedName::new(DIRECTORY)
            .map_or_else(|_| directory.clone(), |name| directory.beneath(name));
        Self { directory }
    }

    /// What it holds now, or nothing where it is not there yet.
    ///
    /// # Errors
    ///
    /// [`Unshared`] where it cannot be read.
    pub async fn read(&self) -> Result<Vec<u8>, Unshared> {
        let name = SharedName::new(FILE)?;
        Ok(self.directory.read(&name).await?.unwrap_or_default())
    }

    /// What it holds past its first `from` bytes, or all it holds where it holds fewer,
    /// having been started anew since.
    ///
    /// # Errors
    ///
    /// [`Unshared`] where it cannot be read.
    pub async fn since(&self, from: usize) -> Result<String, Unshared> {
        let now = self.read().await?;
        let tail = now.get(from..).unwrap_or(&now);
        Ok(String::from_utf8_lossy(tail).into_owned())
    }
}

#[cfg(test)]
mod tests;
