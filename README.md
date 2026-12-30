# autobrr for lemonfiber

**Grabs releases the moment a tracker announces them on IRC.**
The bundle offers autobrr and does not ship it. Without it: releases are found only when
a search or an RSS feed comes round to them.

## How lemonfiber carries it

This repository holds autobrr's manifest and the adapter that speaks lemonfiber's
`release.announce` contract in front of it: a Rust crate built on the core's adapter
kit, into the image `ghcr.io/lemonfiber-plugins/autobrr`, published from every commit on
`main` and from each tag the release train cuts. The adapter reads what autobrr watches,
what each filter has done and what it holds over autobrr's API, with a key it makes for
itself from the account lemonfiber minted. It hands autobrr the download clients and
curators lemonfiber gives, the filters the operator makes in lemonfiber, and each tracker's
key the operator enters once. Each of those filters asks the adapter before it grabs, and
grabs nothing past its limit or while the adapter does not answer. A replayed
line is decided by a second autobrr beside it that holds the operator's filters, calls
back to the adapter instead of grabbing, signs in with an account of its own, and
reaches nothing outside the stack.

autobrr answers its metrics on 9074, a port of their own that is published on this
machine alone: how many networks are connected and how many releases it pushed, as
counts that name no network, filter or release.

## What is here

| Path | What it is |
| --- | --- |
| `plugin.toml` | The plugin's manifest |
| `Cargo.toml`, `src/` | The adapter, built on `lemonfiber-adapter-kit` |
| `Dockerfile` | The adapter's image |
| `config/autobrr/` | The configuration autobrr starts with, written into its configuration directory |
| `recordings/` | What the pinned autobrr answered, which the proofs are held against |
| `tests/pinned/filters.py` | What proves the filters on the pinned autobrr and the adapter's image, in Docker |
| `targets.toml` | The lemonfiber its checks run against, and the core the adapter is built on |
| `status.toml` | The requirements this repository holds |

## Checks

The plugin verdict is one job of spec's
[`first-party-plugin`](https://github.com/lemonfiber/spec/blob/main/.github/workflows/first-party-plugin.yml)
workflow: the manifest as the lemonfiber `targets.toml` names reads it, every proof
against its recording, and every pinned digest. `rust.yml` holds the adapter to its
format, lints, tests, every line covered and its dependency policy. This repository
holds no Python of its own. `just ci` runs the gates that need nothing but this tree.

## Licence

The adapter and the data in this repository are under the licence in `LICENSE`.
autobrr itself is under the GNU General Public License, version 2 or later, and is not
distributed here: this repository names an image, it does not contain one.
