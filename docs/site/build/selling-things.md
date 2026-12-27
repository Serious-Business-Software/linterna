---
title: "Selling things and host services"
weight: 47
description: "Sell unlocks, consumables and subscriptions from a game, with restore, refunds and a ready-made shop, and ask any other host service for answers that replays record. On the App Store and, not yet tried, Google Play."
engine_version: "%%ENGINE_VERSION%%"
---

This page covers purchases and host services, new in v0.10.0. The App Store (iPhone, iPad and Mac) arrived in v0.11.0 and is **tested only against Xcode's test store in the iOS simulator:** not on a device, in the Apple sandbox or in a launched Mac app. Google Play is newer still: its rules are tested on the engine's side, and a debug and a shrunk release app build with it, but **it has not run on a device or an emulator and no purchase has been made**. A game sold as a direct download can sell through a server of your own, which has not been tried with a real payment provider. A game in the browser cannot sell yet.

A game lists what it sells, keeps a `Purchases` in its state, and hands `Play` a store. The engine does the rest: it asks the store, delivers each purchase once even when the game stops halfway, remembers what is owned while offline, and takes back what was refunded. `crates/samples/src/garden.rs` is a whole game with a shop (`cargo run -p samples --bin garden`).

```rust,fragment
use linterna::store::{Period, Product, Purchases};

pub static PRODUCTS: [Product; 3] = [
    Product::unlock("night_garden", "Night garden", "Watch your flowers under the stars.").test_price("$2.99"),
    Product::consumable("plant_food", "Plant food", "Grows ten petals at once.").test_price("$0.99"),
    Product::subscription("garden_club", "club", Period::Month, "Garden club", "Every watering counts twice.").test_price("$1.99"),
];
```

An unlock is owned for good, a consumable is counted and spent, and a subscription is active until it ends. The first name is the product's id at the store. Saves and replays hold a product's place in the list, so only add at the end, and call `.retired()` on one you stop selling instead of removing it.

In the game:

```rust,fragment
fn products() -> &'static [Product] { &PRODUCTS }

fn tick(state: &mut MyState, inputs: &Inputs, ctx: &mut TickCtx) {
    state.store.update(inputs);                      // first, on every tick
    if state.store.owns(NIGHT) { /* the night garden is theirs */ }
    if feeding && state.store.spend(ctx, FOOD, 1) { /* one plant food is gone: grow ten petals */ }
    if let Some(result) = state.store.result() { /* the last purchase ended: result.outcome says how */ }
}
```

`Purchases` belongs in the state and in its hash (`state.store.hash_into(h)`). A save may hold it too: after a start or a load the store says again what is owned, and `ready()` is false until it has. What a consumable gave goes in the profile (`Game::profile`), as the garden's petals do, because an older save would take it away and not give the consumable back.

A ready-made shop is one call inside a screen of your own, and one more for its buttons:

```rust,fragment
linterna::store::ui::panel::<MyGame>(n, &state.store);            // in ui()
linterna::store::ui::handle(&mut state.store, &event, ctx);      // in tick(); true when the event was the shop's
```

It shows each product with the store's title and price, what is owned, Restore purchases (which the App Store requires) and Manage subscription. `panel_with` takes `Words`, for a translated or reworded shop. A shop of your own calls `buy(ctx, product)`, `restore(ctx)` and `manage(ctx)`, and shows a price with `linterna::store::price::<MyGame>(product)` as a label. A price is only ever a label: it differs by country, so no tick can read one.

Then give the game a store:

```rust,fragment
linterna::play::<MyGame>(config).store(linterna::store::on_device::<MyGame>()).run()
```

In an iPhone, iPad or Mac app whose Xcode project has the `LinternaServices` framework, that is the App Store, and in an Android app whose project has `LinternaStore.kt` it is Google Play; see below. Elsewhere on a desktop a debug build gets the pretend store, which takes no money and asks how each purchase should end: bought, cancelled, declined, or waiting for a parent's approval. Manage subscription ends, refunds and approves. A release build without a store, and a phone or tablet app without its part, say that the shop is unavailable. Each store is a `linterna::store::StoreBackend`, and `linterna::store::conformance::check` runs the checks every one must pass.

A desktop game sold as a direct download can sell through a server of yours, which talks to whichever payment provider you pick and holds its keys. Add the engine's `store_http` crate and give the game its `HttpStore`. The player pays in their own browser, on a page the server names, and the game learns how it ended by asking the server, never from the browser. `docs/store-protocol.md` in the engine's repository says what such a server answers. The engine has the client only: there is no server to run yet, and it has not been tried with a real provider. It does not work in a browser build.

To sell through the App Store, say so in the game's manifest:

```toml,fragment
[package.metadata.linterna]
services = ["store"]
```

`cargo xtask ios <game> --xcode` then adds the framework, which holds the only Swift in the app, and `cargo xtask release` does the same for the Mac App Store (a direct download cannot use the App Store). `cargo xtask store <game>` writes `Products.storekit` from `Game::products` and lists what is left to enter in App Store Connect. Write the project again after that, and pressing Run in Xcode buys from the file: no App Store Connect set-up, no network and no money. Sandbox and TestFlight purchases need the products in App Store Connect. A project generated before a change to the framework must be written again.

To sell through Google Play, the same `services = ["store"]` is enough: `cargo xtask android <game>` adds Google's billing library, a Kotlin file and its hooks to the Android project, and the library adds the permissions for billing, internet and network state. A game that sells nothing gets none of them. `cargo xtask store <game>` also prints what to enter in Play Console. Three things differ from the App Store:

- A purchase can wait for a cash payment for days. Nothing is given until it is paid, and it is delivered at the next start if the game was closed.
- Changing to another subscription of the same group happens at once, and what is left of the old one becomes time on the new one. A subscription whose payment failed is not owned, and buying it again opens Google's page to put the payment right.
- A consumable that was used and refunded later keeps its units, since only a server can hear of that refund. Free trials and introductory offers are not shown (queued).

What the owner makes in each console, in order, is in [Set up the stores](../platforms/store-setup.md).

In the browser, name the store in the game's entry: `web::GameEntry::new::<MyGame>(name, config).store(web::services::pretend::<MyGame>)`, and any other integration with `.services(|| vec![..])`. What the player bought is kept in the page's `localStorage`. Browser builds are always optimized, so the pretend store is in one only when you ask for it: `cargo xtask web garden --test-store` builds the sample's page in `dist/web/garden/`, with a banner that says nothing costs money. A game's own web crate turns on the feature `web/test-store` for that, and `cargo xtask release` and `cargo xtask bundle` refuse such a build. A release command of your own should call `devtools::web::refuse_pretend_store` too.

In a test, `TestStore::new().answering(Outcome::Purchased)` buys without asking; `refund`, `expire`, `offline` and `approve_pending` do the rest. `crates/samples/tests/garden.rs` plays a visit to the shop with it.

## Any other service

The store is one user of a general way in. A game asks with an event, `ctx.ask("ask.weather.today", id, value)`, and the answer comes back in `inputs.signal`, one a tick. Answers are part of the recorded inputs, so a replay hears the same ones and never talks to the service. On the other side is a `linterna::services::Service` (`handle` takes a request, `poll` gives the next answer), added with `linterna::play(..).service(MyService::new())`. `linterna::services::conformance::check` checks one.
