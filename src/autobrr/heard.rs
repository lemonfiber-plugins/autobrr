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
use super::known::{Announced, Tracker};
use super::wire::Message;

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
            let pattern = Regex::new(&line.pattern).map_err(|_| {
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

/// The line `tracker` announced `release` with, among the lines `heard` in its channels:
/// the newest of its announcers' lines naming the release.
#[must_use]
pub fn line_of<'a>(
    tracker: &Tracker,
    heard: &'a [(String, Vec<Message>)],
    release: &str,
) -> Option<&'a Message> {
    heard
        .iter()
        .filter_map(|(channel, messages)| {
            tracker
                .channel(channel)
                .map(|announced| (announced, messages))
        })
        .flat_map(|(announced, messages)| {
            messages
                .iter()
                .filter(move |message| announced_by(announced, message))
        })
        .filter(|message| message.msg.contains(release))
        .max_by_key(|message| (instant::seconds(&message.time), fraction(&message.time)))
}

#[cfg(test)]
mod tests;
