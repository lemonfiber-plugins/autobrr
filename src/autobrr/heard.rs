//! What autobrr heard in each announce channel: the lines it keeps in memory, each
//! judged against the patterns its tracker's definition reads announces with.
//!
//! autobrr counts no line it could not read, and at the log level the live instance
//! keeps it records none, so the adapter reads each channel's lines itself and holds
//! each line from one of its announcers against those patterns. A pattern is first held
//! against the lines its definition proves it with, so a pattern read differently here
//! than autobrr reads it is refused, naming its tracker, rather than counting every
//! line it reads as unread.

use std::collections::BTreeMap;

use regex::Regex;

use super::instant;
use super::known::Announced;
use super::wire::Message;

/// `pattern` compiled. Go reads a brace that begins no count as itself, where this reader
/// takes it only escaped.
fn compiled(pattern: &str) -> Result<Regex, regex::Error> {
    Regex::new(pattern).or_else(|_| Regex::new(&braced(pattern)))
}

/// `pattern`, each brace that begins neither a count nor a named class escaped.
fn braced(pattern: &str) -> String {
    let mut written = String::with_capacity(pattern.len());
    let mut rest = pattern.chars();
    while let Some(one) = rest.next() {
        match one {
            '\\' => {
                written.push(one);
                let escaped = rest.next();
                written.extend(escaped);
                if matches!(escaped, Some('p' | 'P' | 'x')) && rest.as_str().starts_with('{') {
                    written.extend(rest.next());
                }
            }
            '{' if !counts(rest.as_str()) => written.push_str(r"\{"),
            _ => written.push(one),
        }
    }
    written
}

/// Whether `after`, what follows a brace, makes it a count: `2}`, `2,}` or `2,4}`.
fn counts(after: &str) -> bool {
    let Some((within, _)) = after.split_once('}') else {
        return false;
    };
    let (least, most) = within.split_once(',').unwrap_or((within, ""));
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    !least.is_empty() && digits(least) && digits(most)
}

/// Each channel's patterns, compiled.
#[derive(Debug, Clone)]
pub struct Patterns {
    each: Vec<Regex>,
}

impl Patterns {
    /// The patterns `announced` reads its lines with, as `tracker` names it.
    ///
    /// # Errors
    ///
    /// Which pattern of `tracker`'s cannot be compiled, or reads a line its definition
    /// proves it with differently, saying nothing of the line.
    pub fn of(tracker: &str, announced: &Announced) -> Result<Self, String> {
        let mut each = Vec::with_capacity(announced.lines.len());
        for (number, line) in announced.lines.iter().enumerate() {
            let pattern = compiled(&line.pattern).map_err(|_| {
                format!(
                    "pattern {} of {tracker}'s definition for {} is not one the adapter reads",
                    number + 1,
                    announced.name
                )
            })?;
            if line
                .tests
                .iter()
                .any(|proven| !pattern.is_match(&proven.line))
            {
                return Err(format!(
                    "pattern {} of {tracker}'s definition for {} does not read the lines it is proven with",
                    number + 1,
                    announced.name
                ));
            }
            each.push(pattern);
        }
        Ok(Self { each })
    }

    /// Whether any of them reads `line`.
    #[must_use]
    pub fn read(&self, line: &str) -> bool {
        self.each.iter().any(|pattern| pattern.is_match(line))
    }
}

/// Whether `message` is one of `announced`'s announcers'.
#[must_use]
pub fn announced_by(announced: &Announced, message: &Message) -> bool {
    announced
        .announcers
        .iter()
        .any(|announcer| announcer.eq_ignore_ascii_case(&message.nick))
}

/// The lines counted unread in one channel, and the newest line looked at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Counted {
    unread: u64,
    newest: Option<(i64, u32)>,
}

/// The lines each channel was heard with that no pattern of its tracker's reads, since
/// autobrr started.
#[derive(Debug, Default)]
pub struct Tally {
    each: BTreeMap<(String, String), Counted>,
}

impl Tally {
    /// Count the lines of `heard`, the lines autobrr keeps of `channel` on `network`,
    /// newer than those counted before, that `patterns` do not read; begun again where
    /// autobrr keeps none it kept before, having started again.
    pub fn count(
        &mut self,
        (network, channel): (&str, &str),
        announced: &Announced,
        patterns: &Patterns,
        heard: &[Message],
    ) {
        let counted = self
            .each
            .entry((network.to_owned(), channel.to_ascii_lowercase()))
            .or_default();
        let at = |message: &Message| {
            (
                instant::seconds(&message.time).unwrap_or_default(),
                fraction(&message.time),
            )
        };
        let newest = heard.iter().map(at).max();
        if newest < counted.newest {
            *counted = Counted::default();
        }
        for message in heard {
            if Some(at(message)) <= counted.newest || !announced_by(announced, message) {
                continue;
            }
            if !patterns.read(&message.msg) {
                counted.unread += 1;
            }
        }
        if newest > counted.newest {
            counted.newest = newest;
        }
    }

    /// The lines counted unread, across every channel.
    #[must_use]
    pub fn unread(&self) -> u64 {
        self.each.values().map(|counted| counted.unread).sum()
    }
}

/// The billionths of a second `written` names past its whole second.
fn fraction(written: &str) -> u32 {
    written
        .split_once('.')
        .map(|(_, rest)| {
            let digits: String = rest
                .chars()
                .take_while(char::is_ascii_digit)
                .take(9)
                .collect();
            format!("{digits:0<9}").parse().unwrap_or_default()
        })
        .unwrap_or_default()
}

/// The name of the group each definition reads a release's name in.
const RELEASE_NAME: &str = "releaseName";

/// The lines `announced`'s definition proves its patterns with, one for each, and what a
/// filter wanting the release they announce matches; none where a pattern is proven with no
/// line, or none names a release.
#[must_use]
pub fn proven(announced: &Announced) -> Option<(Vec<&str>, String)> {
    let mut lines = Vec::with_capacity(announced.lines.len());
    let mut wanted = None;
    for line in &announced.lines {
        let proven = line.tests.first()?.line.as_str();
        wanted = wanted.or_else(|| {
            let read = compiled(&line.pattern).ok()?;
            let named = read.captures(proven)?.name(RELEASE_NAME)?;
            Some(matching(named.as_str()))
        });
        lines.push(proven);
    }
    wanted.map(|wanted| (lines, wanted))
}

/// How many words of a release's name a filter wanting it matches: autobrr writes some
/// trackers' names anew from the parts of the line, and keeps how they begin.
const WORDS: usize = 2;

/// What matches `release` as autobrr matches a filter's releases, where a comma parts two:
/// its first [`WORDS`] words of letters and digits, anything around them.
fn matching(release: &str) -> String {
    let words: Vec<&str> = release
        .split(|one: char| !one.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .take(WORDS)
        .collect();
    format!("*{}*", words.join("*"))
}

#[cfg(test)]
mod tests;
