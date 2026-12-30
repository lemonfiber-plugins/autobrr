# AGENTS.md — lemonfiber-plugins/autobrr

> **Start at the roadmap and board on [lemonfiber.app](https://lemonfiber.app),
> rendered from the report of where every unreleased version stands. Then the
> rules** every repository shares:
> [working in the repositories](https://github.com/lemonfiber/spec/blob/main/50-governance/working-in-the-repositories.md)
> and [the rules for agents](https://github.com/lemonfiber/spec/blob/main/50-governance/ai-contributors.md).
> This file holds only what is true of this repository.

## What this repo is

autobrr as a first-party lemonfiber plugin: `plugin.toml` and the adapter that speaks
the `release.announce@1` contract in front of autobrr. What autobrr watches, what each
filter has done and what it holds are read from autobrr's API; the destinations
lemonfiber gives are written as autobrr's download clients, and the filters it gives as
autobrr's filters, each asking the adapter before a grab; and a replayed line is
decided by a second autobrr beside it, the decider, which grabs nothing. The adapter is
the Rust crate at the root, built on `lemonfiber-adapter-kit` from the core at the
commit `Cargo.toml` pins, into the image the `Dockerfile` builds. `release.yml`
publishes that image from every commit on `main` and from the train's tag. The
[bundle contract](https://github.com/lemonfiber/spec/blob/main/20-architecture/contracts/bundle.md)
says how the catalogue pins this repository and how lemonfiber carries it.

## The rules you cannot break

- **The plugin id is the service's id** (`ARCH-R266`).
- **A replay grabs nothing** (`ARCH-R531`). It is decided by the decider, which holds
  the operator's indexers with a stand-in for every setting, and every filter with its
  actions replaced by one call back to the adapter naming the filter by its place,
  holding no cap, delay, external check, duplicate profile or smart-episode check. The
  decider holds no download client, and no test may give it one.
- **The decider joins no tracker's IRC.** Every network it holds is enabled under its
  tracker's server, as autobrr reads lines only on a running network and finds the
  tracker by its server, but with a stand-in nick, no password, account or invite
  command, and a bouncer on the decider's own loopback where nothing listens, so it
  connects nowhere. Every rehearsal is held inside the stack, publishing and reaching
  nothing, and every service on autobrr's image besides the live one is a rehearsal.
- **Every autobrr runs as the operator's uid**, as the adapter does, so each reads the
  owner-only files the adapter writes for it.
- **The decider is signed in to with an account of its own**, which the adapter makes
  from the system's randomness and keeps owner-only in its configuration directory;
  nothing of the live instance's account reaches it.
- **Every call the decider makes back proves itself with the token in its path**, the
  `decided_token` the core writes to the adapter's `upstream.json`, compared in constant
  time, and is heard only while a replay waits for it; its body is never read.
- **No tracker key is said back.** The operator's tracker keys, the secret
  `tracker-keys`, are written into autobrr and never logged, echoed or named in a
  refusal by their value; a refusal names a line by its number, or an indexer and a
  setting. Every reason and refusal the adapter passes on from autobrr keeps each
  address it quotes to its scheme and host, as a key travels in an address's userinfo,
  query or path, and keeps a schemeless host and path, account and host, or name and
  query to its host or name.
- **lemonfiber touches only what it added.** A download client the operator added in
  autobrr is never replaced or removed; the adapter keeps, owner-only, the names of
  those it added.
- **The live instance logs at `INFO`.** At debug autobrr logs each torrent's address,
  the tracker's key in it. autobrr reads its level from `config.toml` again whenever the
  file changes, so the adapter holds `logLevel = "INFO"` in that file, written for its
  owner alone.
- **Its starting files are under `config/autobrr/`** (`ARCH-R271`).
- **Every service declares `reaches` and `asks_for`** (`ARCH-R270`).
- **No Python here.** The reader is spec's `first-party-plugin` workflow's.
- **No `unwrap`, `expect`, `panic` or indexing** outside tests. The lints in
  `Cargo.toml` are the core's.
- **The core's crates move with the train.** The `rev` in `Cargo.toml` is the core
  commit `targets.toml` names, the same for every `lemonfiber-*` crate.
- **Moving autobrr's digest** means reading each place under *What autobrr does itself*
  again at the new version and recording every response again against the new
  image in the same change; `build.rs` reads `RELEASE` and `DIGEST` from `plugin.toml`,
  their one home.

## What autobrr does itself

What autobrr does with an announce at `v1.92.0`, the version `plugin.toml` pins, read from
its source there. The adapter reports each of these and implements none of them.

- **A line no pattern reads is skipped.** A line its tracker's patterns do not read is
  never made a release (`internal/announce/announce.go:147`); the adapter counts it
  unparsed (`H2-R10`).
- **Only a filter's match is pushed on.** Each release is checked against its indexer's
  enabled filters, highest priority first (`internal/database/filter.go:591`); a filter
  that does not match is passed over (`internal/release/service.go:499`), and only one
  that matches runs its actions, each delivering to the download client or curator it
  names (`H2-R3`, `H2-R4`).
- **One release is grabbed once.** Once one filter's actions run without a rejection, no
  further filter is tried (`internal/release/service.go:602`), however many would match
  (`H2-R12`).
- **A cap is never breached.** A filter at its download cap rejects the match
  (`internal/domain/filter.go:453`), and the adapter answers the filter `capped`
  (`H2-R7`). autobrr counts before it notes the grab it is about to make, so a burst of
  matches can pass its own count.
- **The cap of a filter lemonfiber made holds exactly** (`ARCH-R1090`). Each asks the adapter
  before a grab and grabs nothing without its yes, an adapter that does not answer included.
  A place is kept before the yes, and given back only where autobrr's log says the
  destination turned the release down.
- **A filter the adapter did not make is never written** (`ARCH-R1085`), but for its on and
  off, by its id, on the core's word. What a filter lemonfiber made may hold is what
  `src/autobrr/rules.rs` writes, and `tests/pinned/filters.py` proves both on the pinned
  autobrr.
- **A tracker's refusal is not retried.** A tracker answering a torrent's download with
  401 or 403, or with a status autobrr does not expect, is not asked for it again
  (`internal/domain/release.go:994`, `:1008`) (`H2-R8`).
- **A destination that does not answer leaves the match held.** Its action is recorded
  `PUSH_ERROR` in the release log (`internal/domain/release.go:471`), which the adapter
  answers held until the match is pushed again (`H2-R13`).
