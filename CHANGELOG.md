# Changelog

Linterna follows Semantic Versioning. Releases are source only for now; see the GitHub release page for each tag.

## 0.8.1 (preview)

- Fixed: `cargo xtask new <name>` made a game whose tests were never found, so `cargo test -p <name>` failed on a fresh game. The generated manifest now lets cargo find `tests/<name>.rs`, both in this workspace and with `--path`.

## 0.8.0 (first public preview)

First public release. Deterministic simulation with replay, seek, fork and verify; an agent interface (`linterna mcp`, `linterna repl`); goals and tuning; rollback netcode with a relay; rendering, audio, UI, localization, physics and accessibility; developer tools. macOS, Linux and web are supported; iOS and Android are previews; Windows is untested.
