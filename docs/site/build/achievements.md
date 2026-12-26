---
title: "Achievements and high scores"
weight: 210
description: "How a game declares achievements and high-score tables, reports them from tick, shows them in draw_with, and where the device keeps the record."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers achievements and high-score tables: a game declares them as fixed lists and reports them from `tick`. The reports are events, like sounds and rumble, so they never change the state, a hash or a replay. The window, the iPhone and iPad app and the web player record them on the device, show a toast when an achievement unlocks, and keep them between runs. Headless runs, replays and the agent tools never write anything.

```rust,fragment
use linterna::game::progress::{Achievement, ScoreTable};

static ACHIEVEMENTS: [Achievement; 3] = [
    Achievement::new("first-coin", "First coin", "Pick up a coin."),
    Achievement::new("vault", "The vault", "Find the hidden vault.").hidden(),
    Achievement::new("hoarder", "Hoarder", "Pick up 1,000 coins in all.").target(1000),
];
const FIRST_COIN: u32 = 0; // the index in ACHIEVEMENTS
const VAULT: u32 = 1;
const HOARDER: u32 = 2;

static TABLES: [ScoreTable; 2] = [
    ScoreTable::new("coins", "Most coins", 10),
    ScoreTable::new("fastest", "Fastest vault", 5).lower_is_better(),
];
const MOST_COINS: u32 = 0;

impl Game for CoinRush {
    // ...
    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        if state.picked_up_a_coin {
            ctx.unlock(FIRST_COIN);       // harmless to report again
            ctx.add_progress(HOARDER, 1); // a count kept across runs; unlocks at 1,000
        }
        if state.in_vault {
            ctx.unlock(VAULT);
        }
        if state.run_just_ended {
            ctx.submit_score(MOST_COINS, state.coins as i32);
        }
    }

    fn achievements() -> &'static [Achievement] {
        &ACHIEVEMENTS
    }

    fn score_tables() -> &'static [ScoreTable] {
        &TABLES
    }
}
```

`ctx.progress(id, value)` reports a value reached instead of an amount to add, such as the best combo in a run; the save keeps the highest. Progress stops at the target and unlocks the achievement there, and an achievement without a target only unlocks. The `id` strings are what the save keeps, so never change one once the game ships; the lists themselves can be reordered or grown, and the save keeps the ids a game no longer declares. A report is a position in the list, so a report that names a position past the end of the list is ignored.

Each table keeps its best `size` scores, best first. A score equal to one already in the table ranks below it, so whoever reached a score first keeps the higher place, and a score that only ties the last place does not get in.

On the desktop and on iOS the record is the file `linterna-progress.json` in the `saves` folder of the game's data folder (`linterna::data_dir`, see [Saves](saves.md#where-saves-live); it is not one of the game's `saves/slots`, and cloud sync does not send it anywhere); `linterna::play(config).progress_saves(Some(dir))` keeps it elsewhere and `.progress_saves(None)` keeps nothing. `linterna play` keeps it in `saves/` beside the config, with the shell's save slots. The web player keeps it in the browser's `localStorage` under `linterna.progress.<game>`. A record that cannot be read is moved aside (to `linterna-progress-unreadable.json`, or the same key with `.unreadable` added), reported, and play starts a new one.

To send them to Game Center or Google Play Games as well, see [Leaderboards and friends](leaderboards-and-friends.md).

To show the table or the list, draw them in `draw_with`, which the window, the iPhone and iPad app and the web player call with a `DrawCtx`: the `platform` and safe `view` that `draw_on` and `draw_in` get, and `record`, the device's saved achievements and high scores, read-only. Drawing is not simulation, so reading the record there changes no state, hash or replay; `tick` never gets it. A replay draws the record as it was loaded, and headless screenshots draw with an empty one. Keep the game's other drawing in `draw` (or `draw_on`, `draw_in`) and draw it first with `ctx.draw_without_record::<Self>`, which picks the one the runner would have called:

```rust,fragment
use linterna::game::progress::{DrawCtx, Record};

impl Game for CoinRush {
    // ...
    fn draw_with(state: &State, ctx: &DrawCtx, out: &mut DrawList) {
        ctx.draw_without_record::<Self>(state, out);
        if !state.on_title_screen {
            return;
        }
        for (place, entry) in ctx.record.scores("coins").iter().enumerate() {
            draw_line(out, place, format!("{}. {}", place + 1, entry.score));
        }
        for (n, a) in ACHIEVEMENTS.iter().enumerate() {
            let mark = if ctx.record.is_unlocked(a.id) { "[x]" } else { "[ ]" };
            draw_line(out, 12 + n, format!("{mark} {}", ctx.record.shown_title(a))); // ??? while hidden
        }
    }
}
```

`ctx.record.progress(id)` gives an achievement's progress for a bar. A game that does not override `draw_with` draws exactly as before. Under `Shell`, the game's `draw_with` gets the record while it plays.

The toast shows "Achievement unlocked" and the title at the top centre for three seconds, one at a time, drawn over the game like the debug overlay. It is small and plain, so a game with a look of its own can set `const ACHIEVEMENT_TOASTS: bool = false` on its `Game` and draw a banner itself; achievements are kept either way. A host of its own can do the same with `linterna::runtime::progress::ProgressKeeper`: `after_tick(session.events())` after each step, then `take_unlocked()` for the toasts, and `progress()` for the record (`is_unlocked`, `progress`, `scores`).
