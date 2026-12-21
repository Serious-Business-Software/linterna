# Linterna services, store and accounts contract (HS)

Status: the owner approved lane A (the interface and a pretend store) on 2026-12-21, with owner decision 4. Lanes B to D are proposed and wait for the owner. Revised once after an adversarial review, and again while lane A was built (notes at the end).

## In one page

A game lists what it sells once, in Rust, and asks for a purchase the way it asks for a save. The same game code then sells through the App Store on iPhone, iPad and Mac, Google Play on Android, and a web checkout in the browser.

```rust
static PRODUCTS: [Product; 3] = [
    Product::unlock("full_game", "Full game", "Every level, for good."),
    Product::consumable("gems_100", "100 gems", "Spend them in the shop."),
    Product::subscription("club_yearly", "club", Period::Year, "Club", "New levels every month."),
];
const FULL_GAME: u32 = 0; // the index in PRODUCTS
const GEMS_100: u32 = 1;
const CLUB: u32 = 2;

impl Game for CoinRush {
    fn products() -> &'static [Product] { &PRODUCTS }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.store.update(inputs);                                  // once, at the start of the tick
        if state.pressed_buy     { state.store.buy(ctx, FULL_GAME); }
        if state.pressed_club    { state.store.buy(ctx, CLUB); }     // subscribing is buying
        if state.pressed_restore { state.store.restore(ctx); }
        if state.pressed_manage  { state.store.manage(ctx); }        // the store's own cancel or change screen

        if state.store.owns(FULL_GAME) { /* open the levels */ }
        if state.pressed_sword && state.store.spend(ctx, GEMS_100, 1) { /* give the sword */ }
        match state.store.result() {                                 // set for one tick, when an answer arrives
            Some(StoreResult { outcome: Outcome::Failed, .. }) => { /* say so */ }
            _ => {}
        }
    }
}
```

Accounts work the same way: `state.account.sign_in(ctx, Method::Apple)`, `state.account.signed_in()`, `state.account.sign_out(ctx)`, `state.account.delete(ctx)`. Every player starts as a guest, and signing in is never needed to play.

Underneath both sits one small seam, a **service**: a tick sends a request out as an event, the host does the work, and the answer comes back as a recorded input. Store and accounts are its first two users. Any later integration (leaderboards, notifications, analytics, a review prompt) is an adapter on the same seam and touches no engine crate.

**Build first:** the seam, the store interface and a pretend store that takes no money (lane A below). It runs on a desktop and in the gate, needs no Apple, Google or payment account and no server, and shows whether the interface feels right before any platform code depends on it.

## Purpose and scope

In scope: the service seam; products, buying, subscribing, restoring and checking ownership; accounts; ready-made shop and account panels; the App Store, Google Play and web adapters; the server protocol web sales and cross-device ownership need; what each platform's generated target must contain; and testing without real money.

Out of scope: ads, paid random items (Apple requires disclosed odds, guideline 3.1.1; the engine offers no helper), gifting, physical goods, a storefront for whole games, prices set from the engine, linking out to web checkout from the phone apps (rule 27), and the store inside online matches (rule 8).

"Accounts, maybe some kind of interface" can mean the code a game calls or the screen a player sees. This contract covers both: `accounts::ui::panel` is a working screen a game can drop in.

## What exists today (checked on `develop` 0d2e218, v0.9.0)

- **Purchases: nothing.** (`game::store` and `runtime::app_store` exist, but they make App Store screenshots.) No crate, plan, open branch or open pull request mentions StoreKit, Play Billing, purchases or subscriptions. Work that is not pushed cannot be seen from here.
- **Accounts: the start of one.** `docs/cloud-protocol.md` already gives a player an anonymous identity (`POST /v1/players`), device tokens, and short codes that link another device; `cloud_http::HttpBackend` speaks it (`register`, `link_code`, `join`, `sign_out`). It has no way to delete a player, no sign-in with Apple or Google, and no web transport (`ureq` does not run in a browser). The reference server is the private `linterna-cloud` repository, which was not readable for this design.
- **The provider rule.** Cloud saves were redesigned after the owner ruled that the engine must not be tied to any provider: a trait in a core crate, adapters as their own crates, a conformance suite, and off-by-default features for anything with network code (`docs/superpowers/plans/2026-12-12-cloud-saves.md`). This contract copies that shape.
- **Requests already leave a tick as events.** `ctx.save_to`, `ctx.unlock` and `ctx.save_profile` emit events that hosts act on and replays ignore.
- **Nothing brings an answer back mid-session.** The launch context is fixed at the start (E4 rule 1), and later changes must arrive "only as recorded inputs". That is the missing half, and the seam below adds it.
- **The iOS project has no Swift**, and its Run Script puts the cargo binary in place of the app's executable, so Xcode links nothing (`crates/devtools/src/ios_xcode.rs`). `ios_native` already finds Apple classes by name at run time.
- **The Android project is Kotlin and Gradle** (`android_gradle.rs`) with `minSdk` 26. Its manifest asks only for `VIBRATE`. It has no `INTERNET` permission, so nothing that uses the network from Rust (cloud saves and online play included) can work in a generated Android app today.
- **The Mac bundle** (`xtask/src/bundle.rs`) is unsigned, has no sandbox and covers only the built-in games. Minimum macOS is 13.
- **Prices are text, which state must not hold.** `DrawCtx::record` is the precedent for showing device data without letting it into a tick, and UI strings are resolved by the host.

## Approaches considered

1. **One service seam, with store and accounts as adapters on it (recommended).** One change to `game`, `runtime` and `web`; everything after it is a separate crate. It costs one new field on `Inputs` and the protected test edits in rule 6.
2. **Purchases and accounts wired straight into the runners.** Fewer concepts at first, but each new integration repeats the work in the desktop runner, the web player, replays and tests, which is the opposite of what was asked for.
3. **Build on a hosted purchases service** such as RevenueCat (free under $2,500 of tracked revenue a month, then 1%, on its pricing page on 2026-12-21). It would save server work, but ties the engine to one provider, against the ruling above. It fits later as one more `StoreBackend`.

For how an answer gets back into the game there were two choices. Both keep replays exact:

- **A field on `Inputs` (recommended).** Recording, seeking, moment links, replay queries, branches and the agent all step a session from `Inputs`, so they carry it with no change. `Shell` is the exception and gets its own rules (9 and 10).
- **A separate list beside the inputs, read from `TickCtx`.** No existing test would need editing, but every one of those paths must learn to carry the list, and one that forgets drifts silently.

## Crate ownership

| Crate | Owns | New dependencies |
|---|---|---|
| `game` | `game::signal`: `Signal`, `SignalKind`, `SignalBook`, `Inputs::signal`, `TickCtx::ask`; `game::purchases`: `Product`, `Period`, `Purchases`, `Outcome`, `StoreResult`, `Game::products`; `Shell`'s signal rules; `game::account`: `Account`, `Method`, `AccountResult`; `DrawCtx::services` | none |
| `services` (new) | The `Service` trait, `ServiceHost` (queue, ordering, service strings), its conformance suite. No network, no platform code | none |
| `store` (new) | `StoreBackend`, `StoreService` (the ledger, one purchase at a time, finishing), `TestStore`, bridge messages, `store::ui::panel`, `store::conformance` | none |
| `accounts` (new) | `AccountBackend`, `AccountService`, `TestAccounts`, `accounts::ui::panel`, `accounts::conformance` | none |
| `apple_services` (new native crate) | Rust side of the App Store and Sign in with Apple bridge, on iOS and macOS | `objc2`, `block2`, `objc2-foundation` (approved today only for `ios_native`) |
| `android_native` | JNI side of the Play Billing and Sign in with Google bridge | none |
| `web` | JavaScript bridge to the page's checkout and sign-in; a `fetch` transport | `web-sys` features |
| `store_http` (new) | The web and desktop store adapter over `docs/store-protocol.md` | `ureq`, on native targets only |
| `runtime`, `web` | Hosting a `ServiceHost`: events in after each tick, one signal out before the next | none |
| `linterna` | `Play::store`, `Play::accounts`, `Play::service`; features `store` and `accounts` (on by default, no network code), `store-http` (off) | none |
| `devtools`, `xtask` | Store pieces of the generated targets; `cargo xtask store` | none |

## Contract seam

Signatures omit visibility, derives and bodies unless they matter.

### `game::signal`: the answer half of an event

```rust
/// A host's answer to a game. It mirrors `Event { kind, id, value }`, which goes the other way.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Signal { kind: SignalKind, id: u32, value: i64 }

/// A stable name, hashed at compile time. The top two bits say how the kind behaves, so a host, a book or `Shell` can
/// pass on a service it has never heard of.
struct SignalKind(u32);
impl SignalKind {
    const fn once(name: &str) -> SignalKind;       // news, heard on one tick: `store.result`
    const fn state(name: &str) -> SignalKind;      // stays true until said again, one value per id: `store.owned`
    const fn status(name: &str) -> SignalKind;     // a state whose 0 always means "starting": `store.status`
}

struct Inputs {
    /* existing fields */
    /// At most one signal a tick; `None` is omitted from JSON, so every existing replay reads and writes unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signal: Option<Signal>,
}

/// The latest value of every state and status signal, by kind and id. The host keeps one to say everything again;
/// `Shell` keeps one for its inner game (rule 9). An empty book writes nothing to a hash.
struct SignalBook { /* .. */ }
impl SignalBook {
    fn note(&mut self, signal: Signal);
    fn retell(&self) -> impl Iterator<Item = Signal>;   // each status as 0, then the state, then each status
}

impl TickCtx {
    /// Emits a request for a service: an event whose kind starts with `ask.`, so hosts and `Shell` can tell it from others.
    fn ask(&mut self, kind: &'static str, id: u32, value: i32);
}
```

The kinds are part of the replay format. A number is never reused, and a kind a game or host does not know is ignored.

| Request (event) | `id` | `value` |
|---|---|---|
| `ask.store.buy` | product index | 0 |
| `ask.store.restore`, `ask.store.manage` | 0 | 0 |
| `ask.store.spend` | product index | how many |
| `ask.account.sign_in` | 1 Apple, 2 Google, 3 link code | 0 |
| `ask.account.show_code`, `ask.account.sign_out`, `ask.account.delete` | 0 | 0 |

| Signal | Kind | `id` | `value` |
|---|---|---|---|
| `store.status` | status | 0 | 0 starting, 1 ready, 2 unavailable |
| `store.owned` | state | word index | 32 ownership bits: product `32 * id + bit` |
| `store.balance` | state | product index | units left to spend |
| `store.busy` | state | 0 | 0 idle, -1 restoring, else product index + 1 |
| `store.result` | once | product index + 1, or 0 for a restore | 1 purchased, 2 restored, 3 nothing to restore, 4 cancelled, 5 pending, 6 failed, 7 unavailable |
| `account.status` | status | 0 | 0 starting, 1 off, 2 guest, 3 signed in |
| `account.busy` | state | 0 | 0 or 1 |
| `account.result` | once | 0 | 1 signed in, 2 signed out, 3 deleted, 4 cancelled, 5 wrong code, 6 failed, 7 unavailable |

### `game::purchases`: what a game uses

```rust
enum ProductKind { Unlock, Consumable, Subscription { group: &'static str, period: Period } }
enum Period { Week, Month, Quarter, HalfYear, Year }

struct Product { id: &'static str, title: &'static str, about: &'static str, kind: ProductKind, test_price: &'static str }
impl Product {
    const fn unlock(id: &'static str, title: &'static str, about: &'static str) -> Product;
    const fn consumable(id: &'static str, title: &'static str, about: &'static str) -> Product;
    const fn subscription(id: &'static str, group: &'static str, period: Period, title: &'static str, about: &'static str) -> Product;
    /// The price tests, headless screenshots and the pretend store show, such as "4.99". Real prices come from the store.
    const fn test_price(self, price: &'static str) -> Product;
}

/// Kept in the game's state, updated once a tick, saved and hashed with the rest (like `ButtonEdges`).
struct Purchases { /* status, owned bits, balances, waiting, result */ }
impl Purchases {
    fn update(&mut self, inputs: &Inputs);
    /// Whether the store has said everything it knows since the session started or a save was loaded.
    fn ready(&self) -> bool;
    /// Whether things can be bought now, so a shop can be shown: ready, a store is there, and not an online match.
    fn open(&self) -> bool;
    /// An unlock that is owned, or a subscription that is active now (trials and grace periods included).
    fn owns(&self, product: u32) -> bool;
    /// How many of a consumable are left to spend (rule 17).
    fn balance(&self, product: u32) -> u32;
    /// Spends `n` and returns true, or returns false and spends nothing when fewer are left.
    fn spend(&mut self, ctx: &mut TickCtx, product: u32, n: u32) -> bool;
    /// The product being bought, from `buy` until its result.
    fn waiting(&self) -> Option<u32>;
    /// The answer that arrived this tick.
    fn result(&self) -> Option<StoreResult>;
    /// Does nothing unless `open()` and nothing is waiting. So do `restore` and `manage`.
    fn buy(&mut self, ctx: &mut TickCtx, product: u32);
    fn restore(&mut self, ctx: &mut TickCtx);
    fn manage(&mut self, ctx: &mut TickCtx);
    fn hash_into(&self, h: &mut StateHasher);
}

struct StoreResult { product: Option<u32>, outcome: Outcome }   // `None` for a restore
enum Outcome {
    Purchased,
    Restored,          // a restore finished and something is owned
    NothingToRestore,
    Cancelled,         // the player closed the sheet; show nothing
    Pending,           // waiting for a parent or a slow payment; `Purchased` may come days later
    Failed,
    Unavailable,       // no store, offline, or purchases not allowed on this device
}
```

### Showing prices

A price is the store's own text in the player's currency. It reaches the screen and never a tick:

```rust
ui.button(BUY, store::price::<CoinRush>(FULL_GAME)); // widgets: the host fills in "$4.99"
ctx.services.price(FULL_GAME)                        // `draw_with`: Option<&str>, `None` until the store answers
```

`store::ui::panel::<CoinRush>(n, &state.store)` draws the whole shop (title, description, price, period, Buy, Restore purchases, Manage subscription), themed like every other widget and named for screen readers. `store::ui::handle(&mut state.store, &event, ctx)` acts on its buttons, and `panel_with` takes a game's own `Words`.

### `game::account`

```rust
enum Method { Apple, Google, LinkCode }

/// Kept in the game's state like `Purchases`.
struct Account { /* status, waiting, result */ }
impl Account {
    fn update(&mut self, inputs: &Inputs);
    fn status(&self) -> AccountStatus;             // Off (no accounts here), Guest, SignedIn
    fn signed_in(&self) -> bool;
    fn waiting(&self) -> bool;
    fn result(&self) -> Option<AccountResult>;     // SignedIn, SignedOut, Deleted, Cancelled, WrongCode, Failed, Unavailable
    fn sign_in(&mut self, ctx: &mut TickCtx, method: Method);
    fn show_link_code(&mut self, ctx: &mut TickCtx);
    fn sign_out(&mut self, ctx: &mut TickCtx);
    fn delete(&mut self, ctx: &mut TickCtx);       // the account and its data; the game confirms first
    fn hash_into(&self, h: &mut StateHasher);
}
```

The player's name and a link code are text, so they go to the screen as prices do (`accounts::name()`, `accounts::link_code()`). To enter a code, `sign_in(ctx, Method::LinkCode)` makes the host open its own prompt over the paused game: the system's text dialog on phones, a page dialog on the web, a small engine-drawn one on a desktop. The engine's own text fields record what is typed, so they must not be used for a code. `accounts::ui::panel` draws the screen, Delete account included.

### Host side

```rust
/// One integration. The host calls every method on its frame thread, so none may block. A service says each thing once;
/// the host remembers its state and repeats it to a session that starts later.
trait Service: Send {
    fn name(&self) -> &'static str;                               // "store": it gets `ask.store` and `ask.store.*`
    fn handle(&mut self, event: &Event, now_ms: u64);             // an event this tick emitted for this service
    fn poll(&mut self, now_ms: u64) -> Option<Signal>;            // the next answer
    fn resumed(&mut self, now_ms: u64) {}                         // the app is back in the foreground (rule 15)
    fn sheet(&self) -> Option<Sheet> { None }                     // a question the host draws over the game, for a service with no screen of its own
    fn choose(&mut self, choice: usize) {}                        // the button the player pressed in it
    fn problems(&mut self) -> Vec<String> { vec![] }              // for the developer's log, never the player
    fn text(&self, key: &str, id: u32) -> Option<String> { None } // screen-only text, such as a price
}

/// Where purchases happen. `begin` never blocks; answers come from `poll` whenever they are ready.
trait StoreBackend: Send {
    fn id(&self) -> String;                                       // "app-store", "google-play", "http:https://shop.example.com"
    fn begin(&mut self, request: StoreRequest);
    fn poll(&mut self) -> Option<StoreAnswer>;
}
enum StoreRequest {
    Products(&'static [Product]),
    Refresh,                                                      // what is owned now; must never ask the player to sign in
    Buy { product: String },                                      // HS-18 adds the player tag
    Restore,                                                      // may ask the player to sign in
    Manage,
    Finish(TransactionId),                                        // asked again until answered with `Finished`
}
struct TransactionId(String);                                     // the store's own id or purchase token
struct PlayerTag(String);                                         // a random UUID the server gives a player for purchases; never the player id
struct Listing { product: String, title: String, price: String }  // as the store writes them, in the player's currency
enum StoreAnswer {
    Products(Vec<Listing>),
    Owned(Vec<String>),                                           // the full list, replacing the last one
    Bought { product: String, transaction: TransactionId, quantity: u32 },   // paid, checked, not yet finished
    Ended { product: Option<String>, outcome: Outcome },
    Finished(TransactionId),                                      // the store will not deliver it again
    Refunded(TransactionId),                                      // takes a consumable's units back
    Unavailable(String),
}

/// Who the player is. The token never leaves the host.
trait AccountBackend: Send {
    fn id(&self) -> String;
    fn begin(&mut self, request: AccountRequest);
    fn poll(&mut self) -> Option<AccountAnswer>;
    fn session(&self) -> Option<PlayerSession>;                   // for other adapters: cloud saves, the store server, a relay
}
struct PlayerSession { player: String, tag: PlayerTag, token: String, signed_in: bool }
enum AccountRequest { SignIn(Method), ShowCode, EnterCode(String), SignOut, Delete }
enum AccountAnswer { Session(Option<PlayerSession>), Code { code: String, expires_at_ms: u64 }, Ended(AccountResult) }
```

`CloudBackend` blocks and runs on its own thread. These traits do not, because a purchase sheet belongs to the main thread and a browser has no blocking calls.

### Starting it

```rust
linterna::play::<CoinRush>(config)
    .store(linterna::store::on_device::<CoinRush>()) // the App Store, Google Play, or the pretend store in a debug desktop build
    .accounts(linterna::accounts::server("https://play.example.com"))
    .run()
```

In the browser `web::GameEntry` gains `.store(..)`, `.accounts(..)` and `.services(..)`. An entry is `Copy` and holds only function pointers, so each takes a function that makes the backend (`fn() -> Box<dyn StoreBackend>`), and `.services` one that makes them all (`fn() -> Vec<Box<dyn Service>>`).

## Fixed rules

### Signals and replays

1. **Answers enter only as recorded inputs.** The host puts at most one signal in each tick's `Inputs`, in order. A game reads the store only through `Purchases`, so a replay with purchases replays exactly.
2. **Playback asks for nothing.** Replays, headless runs, clips, screenshots, queries and the agent have no `ServiceHost`. Requests there are only events, and recorded signals still arrive. Every live runner does have one for a game with products, and with no store set up it answers "unavailable", so `Purchases` always hears something.
3. **Everything is said again when a session starts or a save is loaded.** The first tick gets `store.status` 0 (starting), so `ready()` is false at once whatever the save said. Then come ownership, balances and `store.busy`, one a tick, then the final status. That is about four ticks for a small shop. So an old save can never bring back a refunded unlock, lose a new one, or leave Buy stuck on a purchase that ended long ago.
4. **State comes before its result.** When a purchase completes, `store.owned` or `store.balance` arrives before `store.result`, so a game that reacts to `Purchased` already sees what was bought.
5. **Signals hold no personal data.** Only numbers. Prices, names, codes, tokens, transaction ids and player ids never enter `Inputs`, state, saves, replays or bug reports.
6. **Existing code that spells out every `Inputs` field needs one line.** Nine literals in eight frozen test files (`runtime/tests/input_coordinator_contract.rs`; `netplay/tests/` `wire_runs.rs`, `rn10c_fuzz.rs`, `control.rs`, `wire.rs`, `wire_confirmed.rs`, `rn10c_hardening.rs`, `desync_report.rs`) need `signal: None` under `--allow-protected-edits`, so HS-1 needs the reviewer's approval (owner decision 4). Four source literals need it too, and `Inputs::clamped` must copy the signal, or `Session::step` would drop it.
7. **Product indexes are append-only.** Replays and saves hold indexes, so a shipped list only grows. A product no longer sold is marked `.retired()`: it stays owned and is not offered.
8. **No store in online matches (for now).** Every member simulates every tick, so one player's `buy` would run on everyone's device. A host playing online ignores every `ask.` event and sends no signals, and `open()` is false while `inputs.net` is set. Showing what each player owns to the others needs per-player profiles, which the netcode contract leaves out.

### Games inside `Shell`

9. **`Shell` passes the store on to its inner game.** The shell runs the inner game only while playing, and replaces its state on a new run or a return to the title, so signals would otherwise be lost at the title screen. It keeps a `SignalBook` in its own state, feeds the book to the inner game first whenever a run starts or resumes, and holds results that arrive while paused (at most eight). What it feeds is what it records for the run, so its replays stay exact. It forwards `Game::products`.
10. **Watching a run again never asks for anything.** While the shell replays a run it drops every `ask.` event, or a recorded Buy would open a real purchase sheet.

### Buying

11. **Record, then finish, then tell the game.** For each `Bought`, the host writes the transaction to the ledger, then sends `Finish`, then signals. A crash at any point ends with the item delivered once: an unfinished transaction comes back from the store, and the ledger recognises its id. The ledger is the reserved slot `linterna-store-<game>`, named as profiles are so games never share one, and replaced in one atomic step. Each change first merges what the same game in another window or tab has written, a ledger that cannot be read is never replaced, and where there is nowhere to write one no purchase is finished.
12. **Finishing is retried until the store confirms it.** Google refunds a purchase that is not acknowledged within three days, and Apple redelivers an unfinished one.
13. **One purchase at a time.** While one is under way, another `buy` or `restore` does nothing and `waiting()` says what is happening. If the adapter dies, the host answers `Failed`.
14. **Only paid means paid.** `Pending` grants nothing. When it completes, even days later or with the game closed, it arrives as `Purchased` in the next session.
15. **Ownership follows the store.** The host refreshes at start and on each return to the foreground. A refund, or a subscription that ended, clears `owns`. When the store cannot be reached, the ledger's last answer stands: without limit for unlocks, for 30 days for subscriptions.
16. **Restore is a button, never automatic.** Apple's `AppStore.sync()` asks for a password and may only follow a tap. The normal refresh at start already brings purchases back on a new phone; the button is there because Apple's guideline 3.1.1 asks for a restore mechanism.
17. **The ledger holds both sides of a consumable.** It keeps what was bought, refunded and spent, and the balance is what is left, never below zero. `spend` lowers the balance in the same tick and asks the host to record it. Whatever the player gets for it belongs in the game's profile, not in a save slot, or loading an older save would lose the item and not the price. So a game with consumables must set `LAUNCH_CONTEXT`, and one inside `Shell`, which has no profile, may sell only unlocks and subscriptions. `cargo xtask store` and the game's start refuse anything else by name.
18. **Consumables stay on one device until a server holds them.** Neither store returns used-up consumables as owned, so removing the app loses the balance, and the shop panel says so. With an account, each device sends its own bought and spent totals and the server adds them up, so nothing is counted twice. Two devices spending the same units offline end at zero, not below.
19. **Real prices only.** The panel shows the store's own price and, for a subscription, its period beside the button. Until the store answers there is no price and Buy is off.

### Trust

20. **The device checks what it can.** The App Store adapter accepts only transactions StoreKit reports as verified. Play purchases are checked on the server when there is one.
21. **A single-player game may stop there.** A determined player can edit their own device. Anything other players see, and everything sold on the web, is checked by the server.
22. **Keys stay on the server.** No store secret, webhook secret or Apple signing key appears in a game, a repository or a generated project.
23. **The pretend store never ships.** `TestStore` runs only in a debug build, in a test, or with the `test-store` feature, which `cargo xtask web <game> --test-store` turns on because web builds are always optimized. The feature shows a banner over the game, and the release command looks for the banner's words in the built module and refuses it (`devtools::web::refuse_pretend_store`). Any other build with no real store reports `Unavailable`.

### Accounts

24. **Guest first.** A game never requires sign-in to start or to buy. Apple's 5.1.1(v) requires letting people in without a login when an app has no significant account features.
25. **Deleting is built in.** Apple requires deletion inside any app that creates accounts. Google requires it in the app and at a web address. The protocol gains `DELETE /v1/players/me`, the panel has the button, and the server offers a page. Sign in with Apple tokens are revoked on deletion (Apple TN3194), which needs the server.
26. **Google sign-in on Apple devices brings Sign in with Apple.** Guideline 4.8 asks for an equivalent private option beside a third-party login. `AccountService` refuses to start on iOS or a Mac App Store build with Google and no Apple.

### Stores

27. **Phones and the Mac App Store use the platform's own store.** Apple now allows links to outside checkout in its US storefront without an entitlement, and Google does not require Play Billing for US users, but both vary by country, and Google's programs have charged fees on enrolled apps since October 2026. Using the platform store works everywhere, so that is all this contract builds.
28. **What is bought on one platform can work on the others when the player signs in.** Apple's 3.1.3(b) allows it if the same item is also sold in the app, so `cargo xtask store` warns about a product missing from any store the game ships to.

## How it maps to each store

| | App Store (iOS, iPadOS, Mac App Store) | Google Play | Web and direct desktop downloads |
|---|---|---|---|
| API | StoreKit 2, Swift only, iOS 15 and macOS 12 or later; the older Objective-C API is deprecated | Play Billing Library 9 (9.2.1 is current; new uploads need 8 or later, and 9 from September 2027) | `docs/store-protocol.md` to the game's server, which opens the payment provider's checkout |
| `Refresh` | `Transaction.currentEntitlements`, plus `Transaction.unfinished` for consumables | `queryPurchasesAsync` for both product types, at start and in `onResume` | `GET /v1/games/:game/entitlements` |
| Late or outside purchases | `Transaction.updates`, listened to from launch | `PurchasesUpdatedListener` and the `onResume` query | The provider's webhook reaches the server; the game sees it at the next refresh |
| `Buy` | `product.purchase`, with the player tag as `appAccountToken` | `launchBillingFlow`, with the tag as `obfuscatedAccountId` | `POST .../checkout`, then a checkout inside the page (web) or in the browser (desktop) |
| `Finish` | `transaction.finish()` | `acknowledgePurchase` for unlocks and subscriptions, `consumeAsync` for consumables | The server records it |
| `Restore` | `AppStore.sync()`, then refresh | Refresh | Refresh; a guest is asked to sign in or enter a link code |
| `Manage` | `showManageSubscriptions` | Play's subscription screen | The provider's customer page |
| Account needed | An Apple Account, which the system handles | A Google account, which the system handles | A guest player is made at the first purchase, and the panel then offers to link it so a cleared browser does not lose it |

### The bridges

Swift, Kotlin and JavaScript each get one small generated file. All three turn their store's calls into the same JSON messages (`{"owned":["full_game"]}`, `{"ended":{"product":"full_game","outcome":"cancelled"}}`), and one parser in `store` reads them. So the logic lives in Rust and is tested from recorded messages in the gate, and the platform files stay thin enough to check by hand.

**Apple.** StoreKit 2 can only be called from Swift. The generator adds a small framework target, `LinternaServices`, with one Swift class visible to Objective-C. The game loads it from the app's `Frameworks` folder and finds the class by name, as `ios_native` already does for `GCVirtualController`. The Rust build then needs no Swift, and a project without the framework reports `Unavailable`. **This is the least certain part of the design:** it could not be tried here, because it needs a Mac with Xcode. HS-11 is a throwaway check of exactly this, before anything is built on it. The fallback is compiling the Swift file to a static library and linking it from the Run Script.

**Android.** `LinternaStore.kt` sits beside `MainActivity.kt` and talks to `android_native` over JNI, following the existing `onNativeReady` handshake.

**Web.** The page loads the provider's script only when a shop first opens. Checkout stays inside the page, so buying never reloads the game.

## The server

Phones need none for unlocks and subscriptions. Web sales, purchases shared across platforms, consumables that survive a new phone, and Sign in with Apple or Google all do. `docs/store-protocol.md` extends `docs/cloud-protocol.md`, with the same tokens, players and error style:

| Request | Purpose |
|---|---|
| `GET /v1/games/:game/products` | Prices in the player's currency |
| `POST /v1/games/:game/checkout` | Starts a checkout; answers with what the page needs to open it |
| `GET /v1/games/:game/entitlements` | What the player owns, from every store |
| `POST /v1/games/:game/transactions` | An App Store or Play purchase, for the server to verify with that store and attach to the player |
| `PUT /v1/games/:game/spent` | This device's spent totals per consumable |
| `POST /v1/players/me/identities` | Attaches an Apple or Google identity, or signs in to the player that already has it |
| `DELETE /v1/players/me` | Deletes the player, their devices, saves and identities |

Any server that speaks it will do. The reference one would be `linterna-cloud`. A game with no server leaves `store-http` off and still sells on phones.

## How a game adds another service

A service is one type implementing `Service`, in the game's own crate or a shared one:

```rust
struct ReviewPrompt;
impl Service for ReviewPrompt {
    fn name(&self) -> &'static str { "review" }
    fn handle(&mut self, event: &Event, _: u64) {
        if event.kind == "ask.review" { /* call the platform */ }
    }
    fn poll(&mut self, _: u64) -> Option<Signal> { None }   // nothing to say back
}

linterna::play::<CoinRush>(config).service(ReviewPrompt).run()
```

The game calls `ctx.ask("ask.review", 0, 0)` and reads answers, if there are any, from `inputs.signal`. No engine crate changes, and `services::conformance::check` tells the author whether the service keeps the rules.

## Testing without real money

| Stage | How | Needs |
|---|---|---|
| In a test | `TestStore` with a script: buy, cancel, pend then approve, refund, expire, crash before finishing, go offline | nothing |
| In a debug build on a desktop | The pretend store shows its own confirm box with every outcome to choose from | nothing |
| From an agent | `"signal"` in a step's inputs, listed in the schema | nothing |
| iPhone and Mac, local | `cargo xtask store` writes a `.storekit` file from `PRODUCTS`, and the generated scheme uses it. Xcode then runs purchases with no App Store Connect setup and no network | a Mac with Xcode |
| iPhone and Mac, sandbox | A sandbox Apple Account | the products in App Store Connect |
| Android | License testers and test cards, including declined and slow ones. Test purchases that are not acknowledged are refunded after three minutes, which checks rule 12 quickly | a Play Console app |
| Web | The provider's sandbox and test cards | a sandbox account |

`cargo xtask store <game>` prints the product list with what is left to enter in App Store Connect, Play Console and the web provider. It creates nothing in any account.

## What each platform's generated target needs

For the "one build command" work (the platform builders contract, PB), whose rule 12 leaves these settings to this contract. The Apple pieces belong to `build_apple` and the Android ones to `build_android`. None is needed until lanes B to D.

| Target | For purchases | For accounts |
|---|---|---|
| iOS | An embedded `LinternaServices.framework` target with the generated Swift file; `Products.storekit` in the scheme's Run options; the In-App Purchase capability on the app ID; the privacy manifest (open PR #3) must be able to declare collected data once a server receives purchases or player ids, since it now declares none | The Sign in with Apple entitlement; Keychain use for the token |
| Mac App Store | A real app target with the game's own bundle id, signing, the App Sandbox and the outgoing network entitlement; the same framework and `.storekit` file. StoreKit serves only the Mac App Store copy, so a direct download uses the web store | The same entitlement |
| Android | `com.android.billingclient:billing`; the generated `LinternaStore.kt`; an R8 keep rule for its native methods; the `INTERNET` permission | `androidx.credentials` and Google's `googleid`; a web client id |
| Web | The provider's script allowed by the page's security policy; the server address as a build setting; HTTPS; a return address for payment methods that leave the page | Apple's and Google's sign-in scripts, and the page's address registered with each |
| All | `[package.metadata.linterna]` keys: `services = ["store", "accounts"]`, `server_url`, `google_client_id`. One version number for the game, as that work plans. `PRODUCTS` is compiled in, so every platform offers the same list | One server address |

## Error behavior

- Every problem ends as an `Outcome` or `AccountResult`. No adapter error stops a tick, and none reaches the player as raw text.
- `Game::products` is checked when the game starts and by `cargo xtask store`: ids are 1 to 40 characters of `[a-z0-9_]` starting with a letter, are unique; consumables need `LAUNCH_CONTEXT`. A mistake is an error naming the product.
- A product the store does not know has no price and cannot be bought, and is logged once.
- A damaged ledger is set aside, never overwritten (as E4 rule 6 does for a profile), and rebuilt from the store. Unlocks and subscriptions come back; consumable balances do not, and the log says so.

## Conformance tests

1. An `Inputs` without a signal reads and writes byte for byte as today, and every committed replay still verifies.
2. A session with purchases, recorded and replayed, gives the same hash at every tick.
3. After loading a save made before a purchase, before a refund or with a purchase under way, `ready()` is false on the first tick, and once it is true ownership, balances and `waiting` are today's.
4. Rewinding past a purchase and stepping on keeps ownership and never adds to a balance.
5. A crash after each step of rule 11 ends with exactly one delivery.
6. The same transaction delivered three times raises the balance once; a refund takes it back once, never below zero.
7. `Pending` grants nothing; its later approval grants once, also across a restart.
8. A refund and an expired subscription clear `owns`; going offline does not, within rule 15's limits.
9. `waiting` ends for every outcome, when a backend stops answering, and after a load.
10. No signal, state, save, replay or bug report from a scripted purchase holds the test price, transaction id, player id or token.
11. A release build with no real store reports `Unavailable`, and `TestStore` is not reachable from it.
12. Each bridge's recorded messages parse to the expected answers; unknown fields are ignored and malformed messages are `Unavailable`, never a panic.
13. The shop panel always has Restore, shows a period for each subscription, and names each control for screen readers.
14. An account can be deleted from the panel, after which its token is refused and its saves are gone.
15. In a `Shell` game, a purchase made before the title screen is owned in every run, across new runs, quits and pauses; replaying a run in which the player bought something sends the host nothing.
16. In an online match no request reaches a host and `open()` is false.
17. `store::conformance`, `accounts::conformance` and `services::conformance` pass on the test backends, and each adapter runs them against its sandbox by hand.

## Steps

Each step is one gated commit of at most 300 source lines, and any that grows past that is split. Lane B needs a Mac, lane C an Android device or emulator, and lane D a test server and a payment sandbox.

| Step | What | Gate flags expected |
|---|---|---|
| **A: the interface and a pretend store** | | |
| HS-1 | `Signal`, `SignalKind`, `Inputs::signal`, `ctx.ask` | `--allow-protected-edits` for the eight files in rule 6 |
| HS-2 | `SignalBook`; `services`: the trait, `ServiceHost`, conformance | `--allow-new-member services` |
| HS-3 | `game::purchases`: products, `Purchases`, `Outcome` | none |
| HS-4 | `Shell` (rules 9 and 10) | none |
| HS-5 | `store`: the backend trait, the ledger and rule 11 | `--allow-new-member store` |
| HS-6 | `TestStore` and `store::conformance` | none |
| HS-7 | The desktop runner hosts services; `Play::store`, `Play::service`; the online runner ignores requests | protected edits to the `linterna` and `runtime` manifests |
| HS-8 | Prices on screen: UI strings and `DrawCtx::services` | none |
| HS-9 | The shop panel, a sample game that sells an unlock, a consumable and a subscription, the guide section | none |
| HS-10 | The web player hosts services, with `--test-store`, and the garden sample as a page to try it in | protected edits to the `web` manifest |
| **B: App Store** | | |
| HS-11 | Throwaway check: load a Swift framework from a generated project and buy from a `.storekit` file | not merged |
| HS-12 | Approve `apple_services` as a native crate in the gate (merged on its own first) | protected edit to the gate |
| HS-13 | The `apple_services` crate, and `store::on_device()` on Apple systems | `--allow-new-member apple_services`, protected manifest edits |
| HS-14 | The generated Swift file, framework target and scheme | none |
| HS-15 | `cargo xtask store`: the `.storekit` file and checklists | none |
| **C: Google Play** | | |
| HS-16 | The Kotlin file, Gradle dependency, keep rule and permission | none |
| HS-17 | The `android_native` side, and `store::on_device()` on Android | protected manifest edits |
| **D: accounts and the web** | | |
| HS-18 | `game::account`; then `accounts` with `TestAccounts`; then the panel (three steps) | `--allow-new-member accounts`, protected edit to the `linterna` manifest |
| HS-19 | The protocol documents, player deletion, an adapter over today's players and link codes | none |
| HS-20 | The host's own prompt for a link code, one step per platform | none |
| HS-21 | A `fetch` transport, which also opens cloud saves to the web | protected edit to the `web` manifest |
| HS-22 | `store_http`, the page's checkout, shared balances | `--allow-new-member store_http`, protected edit to the `linterna` manifest |
| HS-23 | Sign in with Apple, then with Google, one step per platform | none |
| (server repo) | The reference server's half, with the store checks and webhooks | not gated here |

Lanes B and C can run in either order, or at once. Each is useful alone: after B, a game sells on iPhone.

## Owner decisions

1. **Who takes web payments?** Recommended: Stripe Checkout with Managed Payments. Stripe is then the legal seller, so it handles sales tax and VAT in more than 80 countries, disputes and payment support. US sellers and video games are on its eligible lists, access needs Stripe's review, and it works as a checkout inside the page. It adds 3.5% to Stripe's normal card fee; at a 2.9% plus 30 cent card fee, a $4.99 sale costs about 62 cents. Paddle does the same job for 5% plus 50 cents, about 75 cents on that sale, and offers custom pricing under $10. Both would be adapters behind the server, so changing later does not touch a game.
2. **Whose server holds accounts?** Recommended: the interface allows any, and the first adapter speaks Linterna's own protocol, so a developer can run the reference server or write their own. Adapters for hosted services such as Firebase can follow. Nothing is hosted for other developers' games, since that would make Linterna responsible for their players' data.
3. **Do purchases follow a signed-in player across platforms?** Recommended: yes. Someone who buys the full game on the web then has it on their phone, which Apple allows if the phone app sells it too (rule 28).
4. **May HS-1 edit eight frozen test files?** Recommended: yes, for the lines in rule 6.

Lane A needs only decision 4. The other three can wait until lane D.

## Sources

Read on 2026-12-21, some from copies stored earlier in December.

- Apple: [App Review Guidelines](https://developer.apple.com/app-store/review/guidelines/) (3.1.1, 3.1.1(a), 3.1.3(b), 4.8, 5.1.1(v)), [Transaction](https://developer.apple.com/documentation/storekit/transaction), [currentEntitlements](https://developer.apple.com/documentation/storekit/transaction/currententitlements), [AppStore.sync()](https://developer.apple.com/documentation/storekit/appstore/sync()), [Choosing a StoreKit API](https://developer.apple.com/documentation/storekit/choosing-a-storekit-api-for-in-app-purchases), [StoreKit Testing in Xcode](https://developer.apple.com/documentation/xcode/setting-up-storekit-testing-in-xcode), [TN3194](https://developer.apple.com/documentation/technotes/tn3194-handling-account-deletions-and-revoking-tokens-for-sign-in-with-apple)
- Google: [integration](https://developer.android.com/google/play/billing/integrate), [version deadlines](https://developer.android.com/google/play/billing/deprecation-faq), [release notes](https://developer.android.com/google/play/billing/release-notes), [testing](https://developer.android.com/google/play/billing/test), [US policy](https://support.google.com/googleplay/android-developer/answer/15582165), [account deletion](https://support.google.com/googleplay/android-developer/answer/13327111), [Sign in with Google](https://developer.android.com/identity/sign-in/credential-manager-siwg-implementation)
- Payments: [Stripe Managed Payments](https://stripe.com/managed-payments), [its eligibility](https://docs.stripe.com/payments/managed-payments/eligibility) and [checkout forms](https://docs.stripe.com/payments/managed-payments/update-checkout), [Paddle pricing](https://www.paddle.com/pricing), [RevenueCat pricing](https://www.revenuecat.com/pricing)

## Review notes

- Round 1 (fresh adversarial subagent given this file and the repository, verdict "revise", 13 findings, all taken): `Shell` games lost purchases at the title screen and could replay a Buy (rules 9 and 10, HS-4); consumables moved from a count the game subtracts from to a balance the ledger keeps (rules 17 and 18); online matches ignore requests (rule 8); `waiting` cannot stick after a load, and `ready()` was added (rule 3); the event and signal kinds are now listed, which also removed a 48-product limit; web entries take functions, and the web can use custom services; the ledger is named per game; a link code has a prompt of its own; the pretend store has a web switch; steps split and flags added; `game::store` renamed `game::purchases`, since that name is taken.
- Not verified by anyone yet: loading the Swift framework at run time (HS-11), and whether purchase sheets pause the app on a device.
- While building lane A: a signal kind says whether it is news, state or a status, so no list of state kinds is needed and `Shell` passes on custom services too; the host repeats state from its own `SignalBook`, so a service no longer has a `started` method.
- A store backend answers `Finish` with `Finished`, which rule 12 needs and the first version left out. `Buy` has no player tag until accounts exist (HS-18). A purchase that cannot be written to the ledger is given to the game but not finished, so the store delivers it again rather than the player losing it.
