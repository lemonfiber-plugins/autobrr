//! What autobrr says, made fit to pass on: autobrr's errors quote the addresses it asked,
//! and a tracker's key travels in an address's query and an account in its userinfo, so
//! each address said is stripped of both before anything autobrr said leaves the adapter.

/// What a stripped part of an address is written as.
const STRIPPED: &str = "…";

/// `said`, each address in it stripped of its userinfo and its query.
#[must_use]
pub fn scrubbed(said: &str) -> String {
    let mut kept = String::with_capacity(said.len());
    let mut rest = said;
    while let Some(at) = rest.find("://") {
        let (before, after) = rest.split_at(at + 3);
        kept.push_str(before);
        let end = after.find(ends_address).unwrap_or(after.len());
        let (address, beyond) = after.split_at(end);
        kept.push_str(&stripped(address));
        rest = beyond;
    }
    kept.push_str(rest);
    kept
}

/// Whether `character` ends an address quoted in prose.
fn ends_address(character: char) -> bool {
    character.is_whitespace() || matches!(character, '"' | '\'' | ')' | ']' | '>' | ',' | ';')
}

/// `address`, after its scheme, without its userinfo and its query.
fn stripped(address: &str) -> String {
    let authority_ends = address.find(['/', '?', '#']).unwrap_or(address.len());
    let (authority, path) = address.split_at(authority_ends);
    let host = authority.rsplit_once('@').map_or_else(
        || authority.to_owned(),
        |(_, host)| format!("{STRIPPED}@{host}"),
    );
    let path = path
        .split_once('?')
        .map_or_else(|| path.to_owned(), |(path, _)| format!("{path}?{STRIPPED}"));
    format!("{host}{path}")
}

#[cfg(test)]
mod tests;
