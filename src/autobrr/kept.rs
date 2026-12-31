//! What the adapter keeps, owner-only, in its own configuration directory: a digest of
//! each destination and of the tracker keys it last wrote, which autobrr answers
//! redacted, and which of autobrr's filters it made.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};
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
    /// Those of them autobrr held before they were handed over, taken over as they were the same.
    #[serde(default)]
    pub taken: BTreeSet<String>,
    /// Each one taken over that lemonfiber delivers to no more, left in autobrr.
    #[serde(default)]
    pub left: BTreeSet<String>,
    /// The digest of the tracker keys written, and the indexers they were written into.
    #[serde(default)]
    pub keys: String,
    /// Each filter the adapter made, by the id the core gave it.
    #[serde(default)]
    pub filters: BTreeMap<String, super::making::Made>,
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
