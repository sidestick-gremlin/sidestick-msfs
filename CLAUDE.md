# SideStick's MSFS add-on

A small program that [SideStick](https://github.com/sidestick-gremlin/sidestick) starts and talks to: it reads Microsoft Flight Simulator through SimConnect and sends it SideStick's
commands. This file is for anyone working on the code with Claude Code (or without). SideStick's own CLAUDE.md holds the rules shared by both: the safety on a real PC, the wording,
what never goes in a commit.

## Build and test

```
cargo fmt --all --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo deny check
```

It runs on Windows only. The pure parts build and are tested on Linux and macOS too. No sim is needed for the tests: a real recording is never committed, it holds folders and flights.

**With a SideStick that isn't out yet**: `bash tools/with-sidestick.sh <SideStick's folder>` runs these tests with that folder's code (default: `../sidestick`), in a copy, so nothing of it is committed.

## Layout

- `addon.toml`: what SideStick reads about the add-on: its version, its inputs, its commands, its words. SideStick refuses a field it doesn't know.
- `catalogue.toml`: every variable and event of the SDK, made by `tools/catalogue.ps1`. Facts only, none of Microsoft's descriptions: their licence doesn't allow it.
- `src/simconnect.rs`: the sim's side, the only `unsafe` code. `src/translate.rs`, `watch.rs`, `held.rs`, `values.rs`, `list.rs`: pure, tested anywhere.
- `src/log.rs`: the last two runs' log, in SideStick's logs folder.
- `docs/COMMANDS.md`: the tools to check the sim by hand.
- `tools/release.ps1`: the zip.

## Rules

- **SideStick's code never goes in the exe**: `sidestick-core` is for the tests only. The permission to use SimConnect (SIMCONNECT-PERMISSION.txt) covers this add-on, not SideStick. Each source file starts with the two
  lines that say so (a test checks it).
- **SimConnect.dll is never shipped**: the sim's own is loaded.
- **What the two say to each other changes in SideStick first.** `sidestick-core` in Cargo.toml is the oldest SideStick that `needs_sidestick` names: the tests prove that promise. A new kind of line or field raises
  `format` in `addon.toml` and `needs_sidestick` with it.
- **One version** in Cargo.toml, `addon.toml` and CHANGELOG.md (a test checks it). A published zip is never replaced: a fix is a new number.
- **This repo keeps its name**: SideStick works out the download's address from it.
- The user docs are SideStick's guide. The issues are SideStick's too.
