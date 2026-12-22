# Versioned documentation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** Publish verified, versioned docs for v0.7.0 on linterna.dev with agent-ready outputs.

**Architecture:** Two lanes joined by a file contract. The engine lane owns source pages, checks and the snapshot command. The site lane owns Hugo layouts and every generated output (Markdown twins, `llms.txt`, `llms-full.txt`).

**Tech Stack:** Rust (`xtask`), Hugo, Cloudflare Pages. No new frameworks, no third-party fonts or scripts.

**Spec:** `docs/superpowers/specs/2026-12-20-versioned-docs-design.md`

## Global Constraints

- Docs describe the code at tag `v0.7.0`, never `main`. Checks run in a temp worktree at the tag.
- No em dashes, no emojis, no hard-wrapped paragraphs in any page or code comment.
- Never claim crates.io availability. The public repo URL and release asset names come from the preview-release session; do not invent them.
- Site stays system fonts, no third-party loads. Branch from `develop` in each repo; worktrees under `.worktrees/`.

## The file contract (both lanes depend on it)

- Pages: `content/en/docs/<version>/<group>/<page>.md`, with a `_index.md` per version and per group. Front matter keys: `title`, `weight` (int), `description` (one line, used in `llms.txt`), `engine_version` (must equal the tag's workspace version).
- Groups, in order: `start`, `concepts`, `build`, `agent`, `platforms`, `cloud`, `reference`, `release-notes`.
- Version list: `data/docs_versions.json` as `{"latest": "v0.7.0", "versions": ["v0.7.0"]}`.
- Engine writes only these paths in the site repo. The site generates `llms-full.txt`, `.md` twins and `llms.txt` from them.

## Review Focus

- A doc code block that cannot run on a clean machine: must be marked unchecked in the report, never silently pass.
- A page referencing a flag, tool or API name that does not exist at the tag.
- `latest` pointing at a version whose folder is missing.
- `llms-full.txt` containing Hugo shortcodes or HTML instead of plain Markdown.
- A broken copy button when the clipboard API is unavailable (fall back to a visible text selection).

---

## Engine lane (repo: game-engine)

### Task E1: docs skeleton and static checks
**Files:** Create `docs/site/` tree, `xtask/src/docs.rs`; modify `xtask/src/main.rs`; test `xtask/tests/docs_check.rs`.
**Produces:** `cargo xtask docs check` (exit non-zero on failure) covering front matter, `engine_version`, internal links and anchors, page indexed in its group `_index.md`, style rules (em dashes, emojis, hard wraps).
- [ ] Failing tests (`rejects_missing_front_matter`, `rejects_em_dash`, `rejects_broken_anchor`, `rejects_wrong_engine_version`) against fixture pages; run, see them fail.
- [ ] Implement checks in `xtask/src/docs.rs`; run, see them pass; commit.

### Task E2: write the pages
**Files:** Create `docs/site/**` from `docs/GUIDE.md`, `AGENT-INTERFACE.md`, `ios.md`, `cloud-protocol.md`, one page per GUIDE heading group. Start page has GitHub download steps (clone at a tag; release archive) once the preview-release session supplies the URL; until then leave a marked `TODO(url)` that `docs check` rejects.
- [ ] Split and edit; every claim re-verified against code at the tag; known gaps stated plainly. Commit per group.

### Task E3: runnable and compiled snippets
**Produces:** Info string markers `sh run` (executed in a scratch checkout, exit 0 required), `rust` (compiled as doc-tests in `crates/docs_check`), `rust,fragment` (identifiers only). `docs check` prints an "unchecked blocks" report.
- [ ] Tests `runs_marked_sh_block`, `fails_on_nonzero_exit`, `compiles_rust_block`, `lists_unchecked`; implement; mark blocks across pages.

### Task E4: generated reference
**Produces:** `cargo xtask docs reference` regenerating `docs/site/agent/*` command and tool lists from `linterna --help` and the MCP server schema; `docs check` fails if the committed pages differ from regenerated output. Also checks that every backticked `linterna::` path resolves.
- [ ] Failing drift test, implement, regenerate, commit.

### Task E5: version facts and snapshot
**Produces:** `cargo xtask docs snapshot --tag <tag> --site <path>`: temp worktree at tag, run `docs check`, substitute version facts from `Cargo.toml` and `rust-toolchain.toml`, write pages to `<site>/content/en/docs/<tag>/`, update `data/docs_versions.json`. Refuses a dirty or wrong-tag run.
- [ ] Tests on a fixture repo and fixture site dir; implement; commit.

### Task E6: fresh-agent read test and v0.7.0 snapshot
- [ ] Give a fresh agent only the site's `llms-full.txt` and ask it to build and test a small game; log each doc bug and fix it in `docs/site/`. Record the result in `docs/site/release-notes`.
- [ ] Run the snapshot for `v0.7.0` into a site-repo branch and open the site PR (after the site lane's layouts exist).

## Site lane (repo: linterna-web)

### Task S1: docs section layouts
**Files:** `layouts/docs/{list,single,baseof}.html`, partials for sidebar, version switcher, banner on non-latest versions, prev/next, "On this page"; `data/docs_versions.json`; a fixture version under `content/en/docs/v0.0.0-fixture/` removed before merge.
- [ ] Build against the fixture; check HTML at mobile and desktop in Claude in Chrome, light and dark; commit.

### Task S2: agent outputs
**Produces:** per page a `.md` twin (output format `Markdown`, plain, no shortcodes); per version `/docs/<ver>/llms-full.txt` concatenating pages in weight order with source URLs; `layouts/index.llms.txt` extended with a Docs section (one line per page from `description`) pointing at latest; "Copy page" and "Copy all docs for an agent" buttons (clipboard with selection fallback).
- [ ] Hugo build test (script asserting the files exist, contain no `{{<`, and `llms.txt` lists every page); implement; commit.

### Task S3: routing
**Produces:** `/docs/` and `/docs/latest/` redirect to the newest version via `static/_redirects` (status 302), a Docs link in the header nav.
- [ ] Verify with a local build and `wrangler`-style header check; commit. The homepage "not yet released" copy is changed only on the go from the preview-release session.
