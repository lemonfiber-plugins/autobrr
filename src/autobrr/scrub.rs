//! What autobrr says, made fit to pass on.
//!
//! autobrr's errors quote the addresses it asked whole, as it builds each download
//! address from a tracker's base address and its definition's path. A tracker's key
//! travels in an address's query, in one of its path's segments, or in its userinfo, so
//! each address said keeps only its scheme and its host, and each word that is an
//! account and a host, or a bare host and a path, or a name and a query, keeps only its
//! host or its name.

/// What a stripped part is written as.
const STRIPPED: &str = "…";

/// The message autobrr's error `body` says, scrubbed, where it says one.
#[must_use]
pub fn message(body: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()?
        .get("message")?
        .as_str()
        .filter(|said| !said.trim().is_empty())
        .map(scrubbed)
}

/// `said`, each address in it kept to its scheme and host.
#[must_use]
pub fn scrubbed(said: &str) -> String {
    let mut kept = String::with_capacity(said.len());
    let mut word = String::new();
    for character in said.chars() {
        if ends_word(character) {
            kept.push_str(&stripped(&word));
            word.clear();
            kept.push(character);
        } else {
            word.push(character);
        }
    }
    kept.push_str(&stripped(&word));
    kept
}

/// Whether `character` ends a word an address may be: whitespace or a quote, as nothing
/// else an address may hold ends it.
fn ends_word(character: char) -> bool {
    character.is_whitespace() || matches!(character, '"' | '\'' | '`')
}

/// `word`, kept to the scheme and host of the address it holds, or to its host where it
/// is an account and a host, or a bare host and a path, or to its name where it is a name
/// and a query.
fn stripped(word: &str) -> String {
    let closing = word
        .chars()
        .rev()
        .take_while(|character| matches!(character, ')' | ']' | '>' | ',' | ';' | '.' | ':' | '!'))
        .count();
    let (word, closed) = word.split_at(word.len() - closing);
    let kept = if let Some(at) = word.find("://") {
        let (scheme, address) = word.split_at(at + 3);
        format!("{scheme}{}", authority(address))
    } else if word
        .rsplit_once('@')
        .is_some_and(|(userinfo, _)| userinfo.contains(':') && !userinfo.contains('/'))
    {
        authority(word)
    } else if let Some((host, _)) = word
        .split_once('/')
        .filter(|(host, rest)| is_host(host) && !rest.is_empty())
    {
        format!("{host}/{STRIPPED}")
    } else if let Some((name, _)) = word.split_once('?').filter(|(_, query)| !query.is_empty()) {
        format!("{name}?{STRIPPED}")
    } else {
        word.to_owned()
    };
    format!("{kept}{closed}")
}

/// `address`, without a scheme, kept to its host, its userinfo and all after its host
/// each written as stripped.
fn authority(address: &str) -> String {
    let (userinfo, host) = address
        .rsplit_once('@')
        .map_or((String::new(), address), |(_, host)| {
            (format!("{STRIPPED}@"), host)
        });
    let ends = host.find(['/', '?', '#']).unwrap_or(host.len());
    let (host, rest) = host.split_at(ends);
    format!("{userinfo}{host}{}", beyond(rest))
}

/// What is written for `rest`, the path, query or fragment of an address after its host.
fn beyond(rest: &str) -> String {
    match rest.chars().next() {
        None => String::new(),
        Some(mark) => format!("{mark}{STRIPPED}"),
    }
}

/// Whether `word` reads as a host: a name of labels apart by dots, holding a letter.
fn is_host(word: &str) -> bool {
    word.contains('.')
        && word
            .chars()
            .any(|character| character.is_ascii_alphabetic())
        && word.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | ':')
        })
}

#[cfg(test)]
mod tests;
