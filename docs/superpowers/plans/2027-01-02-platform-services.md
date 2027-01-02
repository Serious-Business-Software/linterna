# Portable game integrations implementation plan

> **For agentic workers:** Use superpowers:executing-plans for one step at a time. Check boxes track integration.

**Goal:** Give developers a native workflow on each platform while keeping games portable and playable offline.

**Architecture:** Game code uses capabilities. The host selects providers at startup and owns UI, credentials, storage and threads. Developer tools consume the same diagnostics as headless tests.

**Tech stack:** Rust, serde, optional Swift and Kotlin hosts, existing project generators and native bridges.

**Spec:** Extend the [phone roadmap](2026-12-25-phone-roadmap.md) under the [working process](../../PROCESS.md). Deliver Apple support first with a second consumer for each shared contract.

## Global constraints

- One branch from current develop per step, one capability, at most 300 changed engine source lines. Plan in LOG before code. Add a new failing test and append its harness pair where required. Preserve existing tests and wire formats.
- Run the focused test red then green, affected suites, formatting, Clippy and applicable defaults-off checks. Commit, run cargo xtask gate, retain the report and integrate only on GATE: PASS. Never stack on unmerged work.
- No new dependencies without approval. No vendor types or framework linkage in game. Keep headless, web and defaults-off builds working. Unavailable features have a visible fallback.
- External replies enter the simulation through recorded inputs. Replay must never repeat purchases, writes, notifications or network calls. Keep wall time, rendering quality and OS state outside ticks.
- Keep diagnostics local by default. Export only with explicit consent. Never include credentials or raw purchase receipts in replay fixtures.

## Review focus

| Failure | Check |
| --- | --- |
| Input tick confused with resulting state index | S1 changes the second recorded hash and checks index 1 |
| A malformed recording looks like a gameplay failure | S1 expects SessionError for bad lengths |
| Report exposes private event data | S1 asserts exact serialized fields |
| An adapter silently needs platform SDKs | S2 runs fixtures on a headless host |
| Late callback after a view closes | Host lifecycle tests deliver a stale completion to a replacement session |

## First delivery — actionable replay failures

- [ ] **S1.** In crates/game/tests/replay_detail.rs add first_difference_is_portable and register it in tests/suite/main.rs. Run `cargo test -p game --test game_tests replay_detail::` and expect missing API. In crates/game/src/replay.rs expose verify_detailed and verify_detailed_in returning Result<Option<ReplayMismatch>, SessionError>. Use one verification pass. Report expected and actual hashes as hex strings or the first unequal event index, including unequal lengths. Keep verify and verify_in compatible. Run the same tests and the game suite. Commit [PLATFORM-1].
- [ ] **S2.** In crates/app/src/registry.rs and the game-verify command add opt-in detailed JSON output. Test in a new crates/app/tests file with plain, divergent, invalid and content-dependent recordings. Freeze a versioned envelope with match, mismatch and error states. Keep current stdout and exit codes by default. Run the app suite and a headless CLI fixture before gating.
- [ ] **S3.** Add an optional XCTest consumer in the Apple project generator. Exercise a bundled recording with the game's verifier on simulator, attach the S2 result to a failure and check generation twice. Keep the verifier independent of UI and host services.
- [ ] **S4.** Add a Gradle test consumer to build_android. Run identical fixtures through JUnit and compare the parsed fields with S3 and desktop CI. Test disabled generation without an Android SDK. Do not require desktop executables on devices.
- [ ] **S5.** Connect runtime report capture to a host share action. Test cancellation, bounded capture, backgrounding and resumed or edited sessions that cannot produce a full replay. Preserve BugBundle validation. Separate private attachments from the diagnostic summary. Gate each native share adapter separately.

## Subsequent milestones

Each row is a sequence of independently tested steps. Write its detailed test plan against the then-current develop tip before implementation.

| Order | Shared boundary | First adapters and evidence required |
| --- | --- | --- |
| 1. Service reliability | Reuse social and store provider interfaces. Exercise pending, cancelled, restored, duplicate and offline responses with fakes. | Game Center sign-in and sandbox StoreKit on hardware, then Play Games and Play Billing test accounts. Record OS, build and outcomes. Never grant twice on retry. |
| 2. Save continuity | Reuse cloud_saves CloudBackend. Require conditional writes, deletion and conflict preservation. | CloudKit then Android or HTTP. Run the same two-writer, account switch and offline recovery tests. Refuse unsafe overwrites when a provider lacks conditional writes. |
| 3. Embedded games | Separate session lifetime, input, rendering surface and events. Verify pause, disposal, stale callbacks and surface replacement headlessly. | Package SwiftUI and UIKit via SwiftPM, then Compose and Android views via Gradle. Resize and remount without duplicate ticks. Keep standalone launch working. |
| 4. Social play | Versioned challenge descriptor with seed, rules, content identity and tick budget. Validate ghost compatibility before playback. | Game activities and Play Games or links. Test wrong content, expired invitations and offline personal bests. Keep score authority separate from replay consistency. |
| 5. Multiplayer | Reuse rollback transport, isolate invitations and discovery. | SharePlay and nearby providers. Test reconnect, late joins, latency and loss against a loopback reference. |
| 6. Device experience | Extend existing input, audio, semantic accessibility and frame-cost APIs one capability at a time. | Controller glyphs, haptics, stylus, VoiceOver and TalkBack, Instruments and Android tracing. Verify identical replay hashes under thermal throttling and reduced motion. |
| 7. Release tools | Read-only capability and packaging checks from each game's declarations. | Xcode and Gradle diagnostics, localized replay captures and signing checks. Test missing SDK and credentials. Distribution remains a separate explicit action. |
| 8. Further hosts | Reuse session commands and diagnostic outputs. | Mac inspection and rewind, widgets and intents, TV controllers and spatial presentation. Prototype Swift gameplay and optional inference only after cross-host replay parity tests. |

The first end-to-end demonstration is a tester sharing a failing run, a developer reproducing it in either IDE and a headless test catching a recurrence. A mismatch locates changed behavior. A regression test still needs an explicit assertion of the intended behavior.
