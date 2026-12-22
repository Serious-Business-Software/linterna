# Changelog

Linterna follows Semantic Versioning. Releases are source only for now; see the GitHub release page for each tag.

## Unreleased

- Added: `cargo xtask release <game>` builds a game for the web, iOS, Mac and Android at one version and one build number, all or nothing, and writes any platform project the game lacks. It uploads nothing. See `docs/release.md`.
- Added: platform builders are plug-ins. A crate that implements `builders::Builder` adds a system, from any repository.
- Added: a browser game sets its UI theme with `web::GameEntry::ui_theme`.
- Fixed: a shipped desktop game that names a config file in its author's source folder starts on its built-in config; it used to stop before its window opened.

## 0.9.0 (preview)

- Added: debug a run. `linterna::game::trace` records a run per tick (state hash, watched JSON-pointer fields, events) and `diff_runs` reports the first tick two runs differ and which fields. `compare_runs` runs two sessions in lockstep and stops at the first difference. `session_with` builds a session after patching the game's config JSON, so an A/B run needs no source edit. Any closure from state to inputs is a bot.
- Added: `cargo xtask new` games now carry `AGENTS.md` and a README that point an agent at the session API and the "Debug a run" recipe in the guide.
- Fixed: a cancelled or interrupted touch leaves the screen pointer before it releases.

## 0.8.1 (preview)

- Fixed: `cargo xtask new <name>` made a game whose tests were never found, so `cargo test -p <name>` failed on a fresh game. The generated manifest now lets cargo find `tests/<name>.rs`, both in this workspace and with `--path`.

## 0.8.0 (first public preview)

First public release. Deterministic simulation with replay, seek, fork and verify; an agent interface (`linterna mcp`, `linterna repl`); goals and tuning; rollback netcode with a relay; rendering, audio, UI, localization, physics and accessibility; developer tools. macOS, Linux and web are supported; iOS and Android are previews; Windows is untested.
