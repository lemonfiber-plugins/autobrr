//! The log level the live instance keeps, written into its `config.toml`.
//!
//! At debug autobrr logs each release it makes with the address it fetches the torrent
//! from, the tracker's key in it, into a log anyone holding its API key may download.
//! autobrr reads its log level from `config.toml` again whenever that file changes,
//! over what its environment says, so the level is held in the file itself: the adapter
//! writes `logLevel = "INFO"` there whenever it says otherwise or nothing.

use lemonfiber_adapter_kit::shared::{Shared, SharedName, Unshared};

/// The file autobrr reads its configuration from.
pub const CONFIG: &str = "config.toml";

/// The key its log level is written under.
const KEY: &str = "logLevel";

/// The level the live instance keeps.
pub const LEVEL: &str = "INFO";

/// The mode its configuration is written with: the owner's alone, as it may hold the
/// operator's credentials. autobrr runs as the operator's uid and gid, the same the
/// adapter runs as, so it reads a file the adapter writes.
pub const MODE: u32 = 0o600;

/// `written`, saying the live instance logs at [`LEVEL`], or none where it says so
/// already.
#[must_use]
pub fn held_at_info(written: &str) -> Option<String> {
    let wanted = format!("{KEY} = \"{LEVEL}\"");
    let mut said = false;
    let mut changed = false;
    let mut lines: Vec<String> = written
        .lines()
        .map(|line| {
            let names_it = line
                .trim_start()
                .strip_prefix(KEY)
                .is_some_and(|rest| rest.trim_start().starts_with('='));
            if !names_it {
                return line.to_owned();
            }
            said = true;
            if line.trim() != wanted {
                changed = true;
            }
            wanted.clone()
        })
        .collect();
    if !said {
        lines.push(wanted);
        changed = true;
    }
    changed.then(|| {
        let mut whole = lines.join("\n");
        whole.push('\n');
        whole
    })
}

/// Hold the live instance whose configuration directory is `directory` at [`LEVEL`];
/// whether its configuration was written.
///
/// # Errors
///
/// [`Unshared`] where its configuration cannot be read or written.
pub async fn hold(directory: &Shared) -> Result<bool, Unshared> {
    let name = SharedName::new(CONFIG)?;
    let written = directory.read(&name).await?.unwrap_or_default();
    match held_at_info(&String::from_utf8_lossy(&written)) {
        Some(held) => {
            directory.write(&name, held.into_bytes(), MODE).await?;
            Ok(true)
        }
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests;
