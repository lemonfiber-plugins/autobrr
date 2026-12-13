//! The trackers autobrr announces for: each IRC indexer the operator set up, with the
//! network, channels, announcers and patterns its definition says it announces with.

use super::wire::{Indexer, Line, Network};

/// How an indexer is read where it is read from IRC.
pub const IRC: &str = "irc";

/// One tracker autobrr announces for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tracker {
    /// The indexer's name, which every read answers the tracker by.
    pub name: String,
    /// The identifier of its definition.
    pub identifier: String,
    /// Whether the operator enabled it.
    pub enabled: bool,
    /// The server it announces on.
    pub server: String,
    /// Each channel it announces in.
    pub channels: Vec<Announced>,
}

/// One channel a tracker announces in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announced {
    /// Its name, `#` and all.
    pub name: String,
    /// The nicks that announce in it.
    pub announcers: Vec<String>,
    /// Each line of an announce in it.
    pub lines: Vec<Line>,
}

/// Each IRC indexer of `indexers`, as its definition says it announces.
#[must_use]
pub fn trackers(indexers: &[Indexer]) -> Vec<Tracker> {
    indexers
        .iter()
        .filter(|indexer| indexer.implementation == IRC)
        .filter_map(|indexer| {
            let irc = indexer.irc.as_ref()?;
            Some(Tracker {
                name: indexer.name.clone(),
                identifier: indexer.identifier.clone(),
                enabled: indexer.enabled,
                server: irc.server.clone(),
                channels: irc
                    .channels
                    .iter()
                    .map(|channel| Announced {
                        name: channel.name.clone(),
                        announcers: channel.announcers.clone(),
                        lines: channel.parse.lines.clone(),
                    })
                    .collect(),
            })
        })
        .collect()
}

impl Tracker {
    /// Whether it announces in `channel` on `network`.
    #[must_use]
    pub fn announces_in(&self, network: &Network, channel: &str) -> bool {
        self.server.eq_ignore_ascii_case(&network.server)
            && self
                .channels
                .iter()
                .any(|announced| announced.name.eq_ignore_ascii_case(channel))
    }

    /// Whether `named` names it, by its name or its identifier.
    #[must_use]
    pub fn named(&self, named: &str) -> bool {
        self.name.eq_ignore_ascii_case(named) || self.identifier.eq_ignore_ascii_case(named)
    }

    /// The channel `channel` names, as it announces in it.
    #[must_use]
    pub fn channel(&self, channel: &str) -> Option<&Announced> {
        self.channels
            .iter()
            .find(|announced| announced.name.eq_ignore_ascii_case(channel))
    }
}

/// The tracker of `trackers` that announces in `channel` on `network`, or none.
#[must_use]
pub fn announcing<'a>(
    trackers: &'a [Tracker],
    network: &Network,
    channel: &str,
) -> Option<&'a Tracker> {
    trackers
        .iter()
        .find(|tracker| tracker.announces_in(network, channel))
}

#[cfg(test)]
mod tests;
