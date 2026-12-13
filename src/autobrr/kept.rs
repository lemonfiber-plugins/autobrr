//! What the adapter keeps, owner-only, in its own configuration directory: a digest of
//! each destination and of the tracker keys it last wrote, which autobrr answers
//! redacted, and the most recent real line a filter matched, which autobrr keeps in
//! memory alone.

use std::collections::BTreeMap;
use std::path::Path;

use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};
use lemonfiber_ports::service::AnnounceLastMatched;
use serde::{Deserialize, Serialize};

/// The file it is kept in.
pub const FILE: &str = "kept.json";

/// The mode it is written with: the owner's alone.
pub const MODE: u32 = 0o600;

/// What is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    /// The digest of each destination written, by its name.
    #[serde(default)]
    pub destinations: BTreeMap<String, String>,
    /// The digest of the tracker keys written, and the indexers they were written into.
    #[serde(default)]
    pub keys: String,
    /// The most recent real line a filter matched.
    #[serde(default)]
    pub last_matched: Option<AnnounceLastMatched>,
}

/// Where it is kept.
#[derive(Debug, Clone)]
pub struct Kept {
    directory: Shared,
}

impl Kept {
    /// Kept in the adapter's configuration directory at `configuration`.
    #[must_use]
    pub fn in_directory(configuration: &Path) -> Self {
        Self {
            directory: Shared::at(configuration),
        }
    }

    /// What is kept, or nothing kept where none is, or what is there is not as kept.
    ///
    /// # Errors
    ///
    /// [`Unshared`] where it cannot be read.
    pub async fn read(&self) -> Result<Held, Unshared> {
        let name = SharedName::new(FILE)?;
        let written = self.directory.read(&name).await?;
        Ok(written
            .and_then(|written| serde_json::from_slice(&written).ok())
            .unwrap_or_default())
    }

    /// Keep `held`, replacing what was kept.
    ///
    /// # Errors
    ///
    /// [`Unshared`] where it cannot be written.
    pub async fn write(&self, held: &Held) -> Result<(), Unshared> {
        let name = SharedName::new(FILE)?;
        let written = serde_json::to_vec(held).unwrap_or_default();
        self.directory.write(&name, written, MODE).await
    }
}

#[cfg(test)]
mod tests;
