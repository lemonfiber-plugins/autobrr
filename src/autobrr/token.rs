//! The minted tokens autobrr's calls back to the adapter prove themselves with, as the
//! core last wrote them.

use std::path::Path;

/// The token `upstream.json` in `configuration` holds as `part`, or none.
#[must_use]
pub fn held(configuration: &Path, part: &str) -> Option<String> {
    lemonfiber_adapter_kit::upstream_in(configuration)
        .ok()
        .and_then(|mut parts| parts.remove(part))
        .filter(|token| !token.is_empty())
}

/// Whether `given` is the token held as `part`, compared in constant time.
#[must_use]
pub fn proves(configuration: &Path, part: &str, given: &str) -> bool {
    held(configuration, part).is_some_and(|mine| lemonfiber_adapter_kit::same_secret(&mine, given))
}
