---
title: "Leaderboards and friends"
weight: 211
description: "Send a game's scores and achievements to Game Center or Google Play Games, open the platform's screens, list friends' scores, and what to add to the manifest. New, and not tried with a real player yet."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers sending what a player earns to Game Center (iPhone, iPad and the Mac App Store) and Google Play Games (Android), and showing leaderboards and friends. It is **new and has not run with a signed-in player:** see [what was checked](#what-was-checked).

A game that already reports [achievements and high scores](achievements.md) keeps reporting them the same way. It says that they go to the player's platform too, and keeps a `Social` in its state for signing in, screens and lists:

```rust,fragment
use linterna::social::{List, Screen, Social};

impl Game for CoinRush {
    const SOCIAL: bool = true;

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.social.update(inputs);                                  // first, on every tick
        if state.social.covered() { return; }                         // the platform's screen is up: stand still
        if state.just_lost { ctx.submit_score(MOST_COINS, state.coins as i32); } // once, on the tick the run ends
        if pressed_scores { state.social.show(ctx, Screen::Board(MOST_COINS)); }
        if pressed_friends { state.social.load(ctx, List::Friends(MOST_COINS)); }
        if pressed_sign_in { state.social.sign_in(ctx); }
    }
}
```

Then give the game a platform:

```rust,fragment
linterna::play::<CoinRush>(config).social(linterna::social::on_device::<CoinRush>()).run()
```

That is Game Center in an Apple app built with it, and Play Games in an Android app built with it. Elsewhere on a desktop a debug build gets a pretend platform with made-up players, which sends nothing. Anything else says that the platform is unavailable, and `state.social.available()` is false, so hide the buttons.

- **The device's own record comes first.** It is kept as before with no platform, offline and signed out. What was earned then waits in a file of its own and is sent when the player signs in or is online again. A second player on the device gets none of the first one's progress.
- **The first sign-in sends what the record already holds**, so an update that adds Game Center does not lose what players earned.
- **Report a finished score once**, on the tick the run ends. Every finished score is sent, not only a new best, because weekly boards need them.
- **Sign in, show and load only on a press.** The platform asks by itself at launch. Loading friends can open its permission dialog. The answer comes in `state.social.result()`: `InSettings` means the player can only sign in from the device's settings now, and `Denied` means the player or a parent does not allow it.
- **Names are for the screen only.** After a load, `rows()` says how many rows there are, at most 25, and `linterna::social::row_name(row)`, `row_rank`, `row_score` and `player_name()` go in a widget as text. A tick cannot read them, and no save or replay holds them.
- **Replays and online matches ask for nothing** and send nothing.

## Add it to the app

```toml,fragment
[package.metadata.linterna]
services = ["social"]                              # with "store" too, if the game sells something

[package.metadata.linterna.game_center]            # optional
friends = "Shows how your friends did."            # without it, friend lists are unavailable on Apple devices
achievements = { first-coin = "com.example.coinrush.first_coin" }
leaderboards = { coins = "com.example.coinrush.coins" }

[package.metadata.linterna.play_games]             # needed for Play Games: without it Android has none
app_id = "123456789012"
achievements = { first-coin = "CgkI_from_the_console" }
leaderboards = { coins = "CgkI_from_the_console" }
```

An achievement or table that `game_center` does not name has the same id at Apple as in the game. Google makes its own ids, so one that `play_games` does not name is not sent.

`cargo xtask social <game>` prints what to make in App Store Connect and in Play Console, says which of Google's ids are missing, and refuses an id the game does not have. It creates nothing in any account. Then write the projects again with `cargo xtask ios <game> --xcode` and `cargo xtask android <game> --gradle`. A game that asks for neither service gets the same project as before, with no new library, entitlement or permission. [Set up the stores](../platforms/store-setup.md) has the whole list for each console.

Both consoles format a score. For a time, submit milliseconds and choose a format there. A board must keep the **best** score, since a waiting score can be sent twice.

## In a test

`linterna::social::TestSocial` signs players in and out, goes offline and shows what was sent. `linterna::social::conformance::check` runs the checks every platform must pass, and a platform of your own is a `linterna::social::SocialBackend`.

## What was checked

- The rules (what waits, for whom, and what is sent again) have tests against the pretend platform.
- Game Center: the generated framework was built by Xcode 27.1 for the simulator, and the messages between the engine and Apple's framework ran on a Mac with nobody signed in. Nobody has signed in, sent a score or opened Apple's screens, on a simulator or a device.
- Play Games: a debug and a shrunk release Android app were built with it, but **its Kotlin was changed a little afterwards and that version has not been compiled**. It has not run on a device or an emulator, and nothing was sent to Google. Google's library adds no permission to the app.
- Android has no friends screen: `Screen::Friends` answers `Unavailable` there, and `List::FriendList` works on both.
- Times are all-time only: daily and weekly lists are queued, and so are Game Center challenges.
