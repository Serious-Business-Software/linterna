# Versioned documentation for linterna.dev

Status: draft for approval, 2026-12-20. Owner: Aaron. Approach A chosen.

## Intent

People and AI agents who make games should be able to learn Linterna from linterna.dev alone, and trust what they read. The docs are versioned per release tag, start at the current tag (v0.7.0), and every checkable claim is checked by a machine against that tag's code before the docs ship.

## Goals

- A `/docs/` section on linterna.dev with one folder per tag (`/docs/v0.7.0/`) and a `/docs/latest/` alias to the newest tag. A version switcher on every page. Pages for older versions carry a banner pointing at latest.
- Audience: game makers, human and agent. Not engine contributors. `docs/LOG.md`, `docs/PROCESS.md` and `docs/superpowers/` are excluded.
- Complete for v0.7.0: everything a game maker can do or must know, including known gaps stated plainly.
- Mechanical fact-checking (see Verification). A doc that fails a check blocks the snapshot.
- Agent-ready: `/llms.txt` (index, latest), `/docs/<version>/llms-full.txt` (whole version in one file), a raw Markdown twin of every page (`<page>.md`), and "Copy page" and "Copy all docs for an agent" buttons.

## Non-goals

- Docs for v0.3.0 to v0.6.0. They stay out; the section structure leaves room for them.
- Translations (the site is English only today).
- Generated rustdoc for every crate. Link to nothing that is not published. A curated API reference is in scope; a full rustdoc mirror is not.
- Engine-internals documentation.

## Anti-goals (failure even if it technically works)

- Prose that describes `main` or a future version and is labelled v0.7.0.
- A claim in the docs that no check covers and that is not marked as unchecked.
- A page layout that makes an agent scrape HTML to get the text.

## Approach (chosen: A)

Considered: (A) source in the engine repo, snapshotted per tag into the site; (B) hand-written per version in the site repo; (C) the site build pulls tags from the private engine repo. A chosen: docs travel with the code, checks run where the code is, and the site build needs no access to the private engine repo. Cost: a two-repo release step.

## Design

### Source and layout (engine repo)

- Source of truth: `docs/site/` in the engine repo (new). Existing `docs/GUIDE.md`, `AGENT-INTERFACE.md`, `ios.md` and `cloud-protocol.md` are the starting material; they are split, edited and moved into it. Each file has Hugo front matter (`title`, `weight`, `description`).
- Page groups: Start (install, first game, samples); Concepts (determinism, seeds, replay, ticks); Build a game (the GUIDE topics, one page each, not one 1000-line page); Agent interface (the `linterna` command line and the MCP server); Platforms (web, iOS); Cloud saves and the cloud protocol; Reference (config keys, input model, error messages, known gaps); Release notes (this version only, short).
- Every page states in front matter `engine_version`, which must equal the workspace version at the tag.

### Verification (runs in the engine repo, as `cargo xtask docs check`)

1. Shell blocks tagged `sh` that are marked runnable are executed in a scratch checkout at the tag; non-zero exit fails. Blocks not marked runnable (long-running, GUI, device) are listed in a report as unchecked, never silently passed.
2. Rust blocks tagged `rust` are compiled (as doc-tests in a docs crate, `crates/docs_check`, or via `cargo xtask` equivalents). Snippets that are fragments are marked `rust,fragment` and checked only for the identifiers they use (see 4).
3. CLI: every `linterna` and `cargo xtask` command and flag in the docs must appear in the real `--help` output; the Agent interface page's command list is generated from `--help`, not typed.
4. API names: every code identifier in backticks that looks like a crate path (`linterna::...`) must resolve in the compiled crate's public API (via rustdoc JSON or a compile probe).
5. MCP: the tool list and each tool's parameters on the Agent interface pages are generated from the running server's schema, and the page is regenerated and diffed in CI.
6. Internal links and anchors all resolve; every page appears in the index; no em dashes or emojis (house style), no hard-wrapped paragraphs.
7. Version facts (Rust version, crate version, supported platforms) are substituted from `Cargo.toml` and `rust-toolchain.toml` at build, not typed.
- A final human-style read: a fresh agent is given only `llms-full.txt` and asked to build and test a small game; failures are logged as doc bugs. Run once before each release, results recorded.

### Snapshot step

- `cargo xtask docs snapshot --tag v0.7.0 --site ~/code/linterna-web` checks out the tag in a temp worktree (so `main` drift is irrelevant), runs the checks, then writes the pages to `content/en/docs/v0.7.0/` in the site repo and updates the version list (`data/docs_versions.json`).
- The snapshot is committed to the site repo through its normal `develop` to `main` PR flow. Never edited by hand in the site repo; hand edits are overwritten.
- Docs for a version are fixed once published, except factual corrections, which are made in the engine repo and re-snapshotted (`v0.7.0` is corrected in place and the page footer shows a "last corrected" date).

### Site (Hugo, `~/code/linterna-web`)

- New section `docs` with its own layouts: sidebar tree, per-page "On this page", prev/next, version switcher, search later (not in v1).
- Outputs per page: HTML, and Markdown (`.md`). Per version: `llms-full.txt`. Site-wide: `llms.txt` extended with a Docs section that links the latest version's pages with one-line descriptions, and a pointer to `llms-full.txt`. `robots.txt` stays permissive for these.
- Copy buttons use the Markdown twin; one click, no JS dependency beyond the clipboard call; the text is the same file agents fetch.
- Styling follows the existing site (system fonts, Tailwind-free as today unless the site already uses it; check before adding anything).
- `/docs/` and `/docs/latest/` redirect to the newest version via `_redirects`/headers, not meta refresh.

### Release process

- Docs ship with each tag: the release checklist gains "run `cargo xtask docs snapshot`, merge the site PR". v0.7.0 is the first snapshot.
- v0.7.0 is verified at the tag, not at `main` (main is one commit past it: the `cargo xtask web` fix). If the docs need that fix to be true, the fix is called out as post-0.7.0 rather than documented as 0.7.0 behavior.

## Constraints

- Branch work from `develop`; docs source PR targets `develop` in the engine repo, site PR targets `develop` in `linterna-web`.
- Site stays on Hugo and Cloudflare; no new framework, no third-party fonts or scripts.
- The engine repo is private; nothing in the site build may need to read it.
- The engine goes public as a preview on GitHub (decided 2026-12-20). The site copy that says "not yet released" must be updated in step with the launch. No crates.io install instructions until it is published.

## Decided by the user

- Audience: people and agents making games.
- Approach A.
- The Start page has clear, step-by-step instructions to get the engine from GitHub (clone at a tag, or download the release archive), then build and run the first sample.
- llms.txt must be clear and detailed, and docs must be easy to copy into an agent.

## Left to the builder

- Page boundaries inside "Build a game" (derive from GUIDE headings).
- Exact generation mechanism for CLI and MCP reference pages.
- Whether the docs-check crate is a workspace member or part of `xtask`.
- Visual design of the docs layout, within the existing site style.

## Open items for the builder to surface, not guess

- The exact public repo URL and release asset names, which the preview-release session confirms. Do not invent them.
- Which GUIDE sections describe features that no longer match v0.7.0 (found by the checks, fixed in the docs).
