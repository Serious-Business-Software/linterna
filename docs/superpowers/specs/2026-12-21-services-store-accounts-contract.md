# Linterna services, store and accounts contract (HS)

Status: the owner approved lane A (the interface and a pretend store) on 2026-12-21, with owner decision 4. Lanes B to D are proposed and wait for the owner. Revised once after an adversarial review, and again while lane A was built (notes at the end). Extended on 2026-12-25 for the phone roadmap with leaderboards, achievements and friends (lane E) and the details of Google Play purchases (lane C), which the owner asked for without a separate approval.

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

Underneath both sits one small seam, a **service**: a tick sends a request out as an event, the host does the work, and the answer comes back as a recorded input. Store and accounts are its first two users. Any later integration (notifications, analytics, a review prompt) is an adapter on the same seam and touches no engine crate.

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
| `social` (new) | `SocialBackend`, `SocialService` (who earned what, sending, retries), `TestSocial`, bridge messages, `social::conformance` | `sha2` (already approved, used by `content`) |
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
| API | StoreKit 2, Swift only, iOS 15 and macOS 12 or later; the older Objective-C API is deprecated | Play Billing Library 9 (9.2.1 is current; new uploads need 8 or later, and 9 from 31 August 2027) | `docs/store-protocol.md` to the game's server, which opens the payment provider's checkout |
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

## Leaderboards, achievements and friends

Added 2026-12-25. Game Center on Apple devices and Google Play Games on Android are adapters on the same seam, as a service named `social`. A game that already reports achievements and scores (`ctx.unlock`, `ctx.progress`, `ctx.add_progress`, `ctx.submit_score`) changes nothing in its rules: it sets `Game::SOCIAL`, lists each platform's ids in its manifest, and the reports it already makes are sent on. The device's own record keeps working with no provider, signed out and offline.

```rust
impl Game for CoinRush {
    const SOCIAL: bool = true;                                       // off by default: nothing below exists for the game
    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.social.update(inputs);                                 // once, at the start of the tick
        if state.social.covered() { return; }                        // the platform's own screen is up: stand still
        if state.just_lost { ctx.submit_score(POINTS, state.score); } // as before: once, on the tick the run ends
        if state.pressed_scores { state.social.show(ctx, Screen::Board(POINTS)); }
        if state.pressed_rivals { state.social.load(ctx, List::Friends(POINTS)); }
        if state.pressed_sign_in { state.social.sign_in(ctx); }
    }
}
```

### What a game uses

```rust
/// Kept in the game's state like `Purchases`, updated once a tick, saved and hashed with the rest.
struct Social { /* status, busy, covered, rows, you, result */ }
impl Social {
    fn update(&mut self, inputs: &Inputs);
    fn ready(&self) -> bool;                         // the provider has said how things stand
    fn available(&self) -> bool;                     // there is a provider to sign in to or use; false in an online match
    fn signed_in(&self) -> bool;                     // false in an online match
    fn sign_in(&mut self, ctx: &mut TickCtx);        // only when the player presses a button
    fn show(&mut self, ctx: &mut TickCtx, screen: Screen);
    fn load(&mut self, ctx: &mut TickCtx, list: List);
    fn busy(&self) -> bool;                          // a sign-in or a load is under way
    fn covered(&self) -> bool;                       // a platform screen is over the game
    fn rows(&self) -> u32;                           // how many rows the last load brought, at most 25
    fn you(&self) -> Option<u32>;                    // which of them is the player
    fn result(&self) -> Option<SocialResult>;        // set for one tick
    fn hash_into(&self, h: &mut StateHasher);
}
enum Screen { Boards, Board(u32), Achievements, Friends }            // the platform's own screens
enum List { Top(u32), Around(u32), Friends(u32), FriendList }        // the number is a table's index
enum Asked { SignIn, Show, Load }
struct SocialResult { asked: Asked, outcome: SocialOutcome }
enum SocialOutcome { Done, Cancelled, Denied, InSettings, Failed, Unavailable }
```

`sign_in`, `show` and `load` do nothing in an online match, while the platform is unavailable, or while the same thing is under way; `show` and `load` also need a signed-in player. `Denied` means the player, a parent or a profile does not allow it, such as reading friends. `InSettings` means the platform no longer lets the game ask, so the game says "sign in from your device's settings". Row text is for the screen only: `social::row_name(i)`, `row_rank(i)`, `row_score(i)` and `player_name()` make a `TextRef::Service`, and `DrawCtx` has the same for a game that draws its own text.

| Request (event) | `id` | `value` |
|---|---|---|
| `ask.social.sign_in` | 0 | 0 |
| `ask.social.show` | table index, or 0 | 1 boards, 2 one board, 3 achievements, 4 friends |
| `ask.social.load` | table index, or 0 | 1 top, 2 around the player, 3 friends on this table, 4 friend list |

| Signal | Kind | `id` | `value` |
|---|---|---|---|
| `social.status` | status | 0 | 0 starting, 1 signed out, 2 signed in, 3 unavailable |
| `social.busy` | state | 0 | 0 or 1 |
| `social.covered` | state | 0 | 0 or 1 |
| `social.rows` | state | 0 | how many rows the screen can show |
| `social.you` | state | 0 | the player's row plus 1, or 0 |
| `social.result` | once | 1 sign in, 2 show, 3 load | 1 done, 2 cancelled, 3 denied, 4 in settings, 5 failed, 6 unavailable |

Kept free for lane K (Game Center challenges and activities): the names `ask.social.activity.*` and `social.activity.*`, screen numbers from 5 (5 is challenges), and list numbers from 5. A host ignores numbers it does not know with `Unavailable`. An activity the player starts from outside arrives as `social.activity.start` with the index of an activity the game lists; its party code is text and goes to the online layer, never into a signal. A challenge needs nothing new from a game, because Game Center feeds it from ordinary scores (rule 34).

### The host's side

```rust
/// One provider. Nothing blocks; answers come from `poll`. Ids are the game's own: the adapter maps them.
trait SocialBackend: Send {
    fn id(&self) -> String;                          // "game-center", "play-games", "pretend", "none"
    fn begin(&mut self, request: SocialRequest);
    fn poll(&mut self) -> Option<SocialAnswer>;
    fn sheet(&self) -> Option<Sheet> { None }        // for the pretend provider
    fn choose(&mut self, choice: usize) {}
}
enum SocialRequest {
    Start,                                           // sign in the way the platform does at launch
    SignIn,                                          // the player pressed the button
    Send { ticket: u32, player: String, unsent: Unsent },   // for that player only; answered with `Sent` for the same ticket
    Show(Page),                                      // boards, one board by id, achievements, friends
    Load { ticket: u32, listing: Listing },          // answered with `Listed` for the same ticket
}
enum Unsent {
    Achievement { id: String, progress: u32, target: u32, done: bool },  // the total so far, never an amount to add
    Score { table: String, score: i32 },
}
enum SocialAnswer {
    Player(Option<Player>),                          // who is signed in now; said again whenever it changes and after each `Start`
    Guest,                                           // somebody is, but without a lasting id, so nothing can be kept for them
    Sent { ticket: u32, delivery: Delivery },        // Taken, Later(why) or Refused(why)
    Listed { ticket: u32, rows: Result<Vec<Row>, SocialOutcome> },   // or why there are none
    Covered(bool),
    Ended { asked: Asked, outcome: SocialOutcome },
    Unavailable(String),
    Unknown(String),                                 // a message this engine is too old for: logged once, changes nothing
}
struct Player { key: String, name: String }          // the platform's lasting id for this player in this game
struct Row { rank: String, name: String, score: String, you: bool }
```

`SocialService` owns everything a provider should not have to: who earned what, what still has to be sent, retries, one request at a time. It reads reports through a new defaulted method, `Service::report(&mut self, report: Report, now_ms: u64)`, which `ServiceHost::events` calls for each achievement or score event. `store` and every custom service ignore it unchanged.

```rust
linterna::play::<CoinRush>(config).social(linterna::social::on_device::<CoinRush>()).run()
```

`on_device` is Game Center in an app built with it, Play Games in an Android app built with it, the pretend provider in a debug desktop build, and otherwise none. In the browser `web::GameEntry` gains `.social(fn)`; there is no real provider for the web, and the pretend one is not offered there (queued), so a game without its own hears "unavailable".

### Rules

29. **A game asks for it by name.** `Game::SOCIAL` is false by default. Then no social service is hosted, no signal is sent, and recordings are byte for byte what they were. When it is true, every live runner hosts a social service, at worst one that says "unavailable", so a save from a phone never leaves `signed_in()` true on a platform without a provider. `Shell` forwards it. `services = ["social"]` in the manifest is what adds a platform's code: without it the generated projects have no new dependency, entitlement, permission or file.
30. **The device's record comes first.** The local achievements and tables are written exactly as today, whatever the provider does. The provider is never read back into them: an achievement earned on another device shows on the platform's own screen, not in the game's list (queued).
31. **Earned things wait until they are sent.** The service keeps its own document, `linterna-social-<game>`, beside the store's ledger. It holds, for each player, each achievement's progress (a finished one always counts as its full target, even if an update raised it) and how much of it the platform has taken, and each table's best score not yet taken. Every change is written on the tick it is made, as the device's own record is. Something leaves the document only when the platform has answered `Taken`. `Later` waits 5 seconds, then twice as long each time up to ten minutes, and starts over on a return to the foreground or a sign-in. One thing is sent at a time, each in turn, so one that keeps failing delays the others but never stops them, and the wait ends when anything is taken. Progress that does not finish an achievement is sent at most every ten seconds for each. One with no answer after 30 seconds counts as `Later`, though a `Taken` that comes after that still counts. `Refused` (an id the platform does not know, or none listed) is logged once and left until the next launch.
32. **Sending twice is harmless.** Achievements are sent as totals, which neither platform lowers, never as amounts to add. A score that was taken and then lost its answer is sent again, and a board that keeps the best score is unchanged by it. So boards must keep the best score: Game Center also has boards that show the most recent one, which this does not support, and `cargo xtask social` says which kind to choose.
33. **Earned things belong to a player.** They go to whoever is signed in, or to whoever was last signed in on this device once the platform says that nobody is. Until it has said who is there, at each start and each return to the foreground, they wait in a part of their own and nothing is sent; its answer decides whose they are. The same goes from the moment the platform can no longer say who is there. Once a player has what waited, nobody else can get it, whoever comes next. If nobody ever signed in they wait there for the first player who does, together with what the device's record holds the first time the document is made, so a game that adds this in an update loses nothing. A document that is damaged is set aside and starts empty, since the device's record mixes everybody's; one that cannot be read or set aside is never replaced. What a `Guest` earns is kept only in the device's record, and the game hears "signed out": what was earned since the platform was asked is dropped, and what waited before that waits on. Asked several times without an answer, it is the first that counts. A second player starts from nothing: the first one's progress is never given to them. Players are kept under a hash of the platform's id, the last eight of them and any other with something still to send. Each `Send` names its player, and the adapter compares that with who is signed in at the moment it calls the platform, answering `Later` if it is somebody else. Otherwise a player who changed accounts while the game was in the background would be given another one's score.
34. **Every finished score is sent, not only a new best.** A weekly board and a Game Center challenge both need it. Scores that wait are the exception, offline or behind another one: only the best of them is kept for each table, so a challenge can miss attempts. A game submits once, at the end of a run.
35. **Signing in is the platform's business.** `Start` runs at launch, as both platforms ask. What the platform shows then is its own, and it is never repeated by the engine. A player who declines plays on, sees nothing more, and can press the game's button. Nothing in a game waits for a sign-in, and a sign-in or load with no answer ends as `Failed` after two minutes.
36. **`covered` stops the game, the engine does not.** While a platform screen is up the service says `covered`, and the game stands still, as in the example. The adapter must say when its screen has closed, by looking at the screen itself and not only by waiting to be told, or the game would stand still for good; an adapter that cannot tell never says `covered`. A return to the foreground on Android always clears it, since there the screens are other activities.
37. **Friends only on a press, and only on the screen.** Reading friends can open the platform's consent dialog, so `load` runs only when asked and the engine never repeats it. Names, ranks and scores of other people live in memory until the next load, a sign-out or the end of the program. A list belongs to the player who asked for it: when somebody else, a guest or nobody is there, the rows are cleared and a list that has not come yet ends as `Failed`. Each request has a ticket and its answer names it, so one that comes late is shown to nobody, not even to a player who has asked for a list of their own since. Names, ranks and scores are never written, logged, put in a signal or sent anywhere, and neither is the player's own name or id. An adapter gives a reason as the platform's error code or a fixed phrase, never the platform's text, and a message the bridge cannot read is logged by its first key alone: Apple forbids storing them after consent ends, and Google limits them to 30 days.
38. **Nothing is sent from a replay or an online match.** Playback has no services. `Shell` drops reports as well as requests while a run is watched again, which also stops the device's own record from entering the same score twice, as it does today. An online match hosts no services (rule 8), so what is earned there is not sent (queued).
39. **The ids live in the manifest.** The engine's types hold only the game's own ids. The project generator reads the maps below and writes them into the platform's file. For Game Center a missing entry means the platform's id is the game's own. For Play Games every id is made by Google, so a missing entry means it is not sent. The generator refuses an entry for an id the game's code does not have when it can run the game, and `cargo xtask social <game>` prints what is left to make in each console.
40. **The pretend provider never ships**, by rule 23's terms.

```toml
[package.metadata.linterna]
services = ["store", "social"]

[package.metadata.linterna.game_center]           # optional
friends = "Shows how your friends did."           # iOS asks with this text; without it, friend lists are unavailable
achievements = { first_win = "com.example.coinrush.first_win" }
leaderboards = { points = "com.example.coinrush.points" }

[package.metadata.linterna.play_games]            # needed for Play Games; without it Android has no provider
app_id = "123456789012"
achievements = { first_win = "CgkI_from_the_console" }
leaderboards = { points = "CgkI_from_the_console" }
```

### How it maps to each platform

| | Game Center | Google Play Games |
|---|---|---|
| Library | GameKit in the system; the app's deployment target stays iOS 16 and macOS 13 | `play-services-games-v2` 22.1.0, which needs `minSdk` 23 (ours is 26) |
| `Start` | Sets `authenticateHandler`. The first sign-in screen it hands over is shown; a later one is held until `SignIn`. The handler is set once. A later `Start` is answered from `GKLocalPlayer` after a second, so that a change of account made in the system's settings is seen first. Until the handler has answered once, nobody signed in means only that nobody knows yet, so nothing is said unless a player is signed in; `GKPlayerAuthenticationDidChange` reports any change after that | The library signs in by itself at launch, and may offer to make a profile; `isAuthenticated()` reports the end. An error there, or when asking who the player is, is `Unavailable` and never signed out, so what waits is not given to the last player |
| `SignIn` | Shows the held screen, or answers `Done` if signed in. Otherwise `Failed` after a connection error, `Unavailable` when the player has no lasting id, and else `InSettings`: Apple has no call for asking again | `signIn()` |
| Player key | `gamePlayerID`, only when `scopedIDsArePersistent()`; otherwise signed out | `getCurrentPlayerId()` |
| Achievement | `GKAchievement.percentComplete`, a whole number: 100 when done, else at most 99. The system's banner is off, since the game shows its own | No target, or a target of 1: `unlockImmediate`. Otherwise `setStepsImmediate`, one step for each unit up to 10,000. Above that it is scaled and rounded down, a total of 0 steps is answered `Taken` without a call, and the last step is sent only when it is done |
| Score | `GKLeaderboard.submitScore` | `submitScoreImmediate` |
| `Taken` | The call returned without an error. Offline, GameKit says it keeps and resends what it accepted | The task succeeded |
| `Later` | Any error not listed under `Refused` | `NETWORK_ERROR`, `NETWORK_ERROR_OPERATION_FAILED`, `SIGN_IN_REQUIRED` and anything unlisted |
| `Refused` | No such board or achievement, `gameUnrecognized`, `notSupported`, `invalidParameter` | No id listed, an unknown achievement, an achievement of the wrong type, `APP_MISCONFIGURED`, `DEVELOPER_ERROR`, `GAME_NOT_FOUND`, `LICENSE_CHECK_FAILED`. (`ACHIEVEMENT_UNLOCKED` is `Taken`) |
| Screens | `GKGameCenterViewController`. It is deprecated since iOS 26 but still there in 27.1, and unlike `GKAccessPoint.trigger` the game can see it close. Friends: `GKAccessPoint.triggerForFriending`, iOS and macOS 26 | Intents for boards, one board and achievements, started for a result. Friends: `Unavailable` |
| `Covered` | While the view controller, or the sign-in screen, is in a window, looked at once a second. Never for friends, whose closing Apple does not report | From the start of the intent until its result or the next resume |
| Lists | `loadEntries`, 25 rows, all time | `loadTopScores`, `loadPlayerCenteredScores`, 25 rows, all time |
| Friends on a table | `.friendsOnly` | `COLLECTION_FRIENDS`; `FriendsResolutionRequiredException` opens Google's dialog once, for that press |
| Friend list | `loadFriends`, with the `friends` text | `loadFriends`, first page |
| Project | A second Swift class, `LinternaGameCenter`, in the same framework; the `com.apple.developer.game-center` entitlement; `NSGKFriendListUsageDescription` when `friends` is set | `LinternaPlayGames.kt`; the app id as a string resource, since a bare number would be read as one; a small `Application` class, where Google says to start the library |

Scores are whole numbers and mean whatever the game says. Both consoles format them: for a time, submit milliseconds and choose the format there. Game Center's time formats count hundredths at the finest, so a board in milliseconds uses a number format with three decimals.

The Apple framework holds one Swift file per service, and only those the game asks for. Kotlin files, Gradle lines, string resources and the hooks in `MainActivity` work the same way: a game with neither service gets the project it gets today, byte for byte.

**The bridge.** `Link` moves from `store::bridge` to `services` and is re-exported, and `social::bridge` speaks JSON lines like the store's:

| Requests | Answers |
|---|---|
| `"start"`, `"sign_in"` | `{"player":{"key":"..","name":".."}}`, `"signed_out"`, `"guest"` |
| `{"achievement":{"ticket":1,"player":"..","id":"first_win","progress":3,"target":10,"done":false}}` | `{"taken":1}` |
| `{"score":{"ticket":2,"player":"..","table":"points","score":120}}` | `{"later":{"ticket":2,"why":".."}}`, `{"refused":{"ticket":2,"why":".."}}` |
| `{"show":{"screen":"board","table":"points"}}` | `{"covered":true}`, `{"ended":{"asked":"show","outcome":"done"}}` |
| `{"load":{"ticket":3,"list":"friends","table":"points"}}` | `{"rows":{"ticket":3,"rows":[{"rank":"1","name":"..","score":"..","you":true}]}}`, `{"no_rows":{"ticket":3,"outcome":"denied"}}` |
| | `{"unavailable":".."}` |

Unlike the store's bridge, an answer it cannot read is logged once and otherwise ignored, so a newer platform file can say more to an older engine.

## Google Play purchases in detail

Added 2026-12-25, for lane C. Rules 1 to 23 hold unchanged. This says how the Kotlin file keeps them with Play Billing Library 9.2.1.

- **The catalog.** Kotlin must know what kind each product is, which the App Store tells Swift itself. `BridgeStore::with_catalog` therefore sends `{"catalog":[{"product":"gems_100","kind":"consumable"},{"product":"club_yearly","kind":"subscription","group":"club"}]}` where `BridgeStore::new` sends `{"products":[..]}`. Kinds are `unlock`, `consumable` and `subscription`. Every other message is the same for both stores.
- **The transaction id** is `use:` or `keep:` and then the purchase token. It says how to finish the purchase even in a later session, and it is the token, not the order id, that Google says to recognise a purchase by. A promo code has no order id.
- **`Finish`** consumes a `use:` purchase and acknowledges a `keep:` one. It answers `finished` when Google says OK, or when the purchase is already acknowledged. If Google says the item is not owned, that can come from a stale cache, so the file asks what is owned again. Only if that works and the token is not in it is the purchase over: a `use:` one was consumed before, so it is `finished`, and a `keep:` one was refunded, so it is `refunded`, followed by a fresh `owned`. Any other answer says nothing, and rule 12's retry comes back. Google refunds what is not acknowledged within three days of payment, and rule 12 retries at every start and every few minutes, so only a player who never opens the game again in that time is refunded.
- **`Refresh`** asks for one-time purchases and subscriptions separately, only for the kinds in the catalog, and waits for both. If either fails it says nothing about ownership, so an error never removes an unlock. Otherwise it says `bought` for each paid purchase that is not acknowledged, and for each consumable still there, and then `owned` with every paid unlock and subscription. It runs at start and on each return to the foreground (rule 15).
- **Pending.** A purchase in the pending state is never granted, listed as owned, acknowledged or consumed. The listener's news of one ends that buy with `pending`. When it is paid the listener or the next refresh says `bought`. One that is cancelled just disappears, and there is nothing to tell the player.
- **Buying what is already owned** makes Google answer "already owned": the file refreshes and then says `failed`. A `bought` for a purchase that is already recorded ends the buy of an unlock or a subscription as purchased, as today, but not that of a consumable: it is only finished again, since no units were added and the player's new purchase may still be under way.
- **Changing a subscription.** If the player holds another product of the same `group`, the buy names the old product and its token with the mode `WITH_TIME_PRORATION`, which switches at once in either direction and turns what is left of the old one into time on the new. (Charging the difference works only for an upgrade.) A refresh follows, so that the old product stops being owned. Groups are the game's own idea: Google has none. Subscriptions are queried with the suspended ones (a failed payment) included. One of those is never owned or delivered, but it still counts as held: buying it, or another of its group, opens Google's subscription page, where the payment can be put right, and ends as `failed`. Otherwise the player could end up paying for both.
- **Restore** is a refresh, then `ended` with `restored`, which the service turns into "nothing to restore" when nothing is owned. **Manage** opens Google's subscription page for the app.
- **Refunds.** A refunded unlock or subscription that was also revoked leaves the query, and rule 15 clears it. A consumable that was consumed and refunded later cannot be seen without a server, so its units stay. The same goes for one that could not be consumed for three days and was refunded for it, which looks the same from the device. That is a known gap until `store_http`.
- **Quantity.** The player can buy several at once if the console allows it: `quantity` passes through, and one consume finishes them all.
- **Threads.** The purchase screen opens on the main thread. Callbacks may come on any thread and only add a line to the queue Rust reads.
- **Prices** are the first one-time offer's, or the base plan's full price for a subscription; product details are asked for again before each purchase, because Google says stale ones can fail. Free trials and introductory offers are not shown or used (queued).

## Testing without real money

| Stage | How | Needs |
|---|---|---|
| In a test | `TestStore` with a script: buy, cancel, pend then approve, refund, expire, crash before finishing, go offline | nothing |
| In a debug build on a desktop | The pretend store shows its own confirm box with every outcome to choose from | nothing |
| From an agent | `"signal"` in a step's inputs, listed in the schema | nothing |
| iPhone and Mac, local | `cargo xtask store` writes a `.storekit` file from `PRODUCTS`, and the generated scheme uses it. Xcode then runs purchases with no App Store Connect setup and no network | a Mac with Xcode |
| iPhone and Mac, sandbox | A sandbox Apple Account | the products in App Store Connect |
| Leaderboards and achievements | `TestSocial` with a script, or the pretend provider in a debug desktop build, which asks how each sign-in should end | nothing |
| Game Center on a device | A development build. Apple has no separate test servers, so scores are real ones and are deleted in App Store Connect before release | the app and its boards in App Store Connect |
| Play Games on a device | Tester accounts on an unpublished Play Games project | a Play Console game with its credentials |
| Android | License testers and test cards, including declined and slow ones. Test purchases that are not acknowledged are refunded after three minutes, which checks rule 12 quickly | a Play Console app |
| Web | The provider's sandbox and test cards | a sandbox account |

`cargo xtask store <game>` prints the product list with what is left to enter in App Store Connect, Play Console and the web provider. It creates nothing in any account.

## What each platform's generated target needs

For the "one build command" work (the platform builders contract, PB), whose rule 12 leaves these settings to this contract. The Apple pieces belong to `build_apple` and the Android ones to `build_android`. None is needed until lanes B to D.

| Target | For purchases | For accounts |
|---|---|---|
| iOS | An embedded `LinternaServices.framework` target with the generated Swift file; `Products.storekit` in the scheme's Run options; the In-App Purchase capability on the app ID; the privacy manifest (open PR #3) must be able to declare collected data once a server receives purchases or player ids, since it now declares none | The Sign in with Apple entitlement; Keychain use for the token |
| Mac App Store | A real app target with the game's own bundle id, signing, the App Sandbox and the outgoing network entitlement; the same framework and `.storekit` file. StoreKit serves only the Mac App Store copy, so a direct download uses the web store | The same entitlement |
| Android | `com.android.billingclient:billing:9.2.1`, which adds the billing, internet and network state permissions by itself; the generated `LinternaStore.kt`; hooks in `MainActivity`, whose keep rule already covers native methods. The generator adds no permission of its own for Play purchases | `androidx.credentials` and Google's `googleid`; a web client id |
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
18. A game without `Game::SOCIAL` records the same bytes as before with a social backend given, and sends the backend nothing.
19. An unlock and a score earned offline, signed out or before the first sign-in are sent once the player signs in, also after a restart, and nothing is sent twice after `Taken`.
20. A score is never sent for a player other than the one who earned it, even when the player changes while it waits or is under way.
21. A crash between `Taken` and the next write sends again and never loses.
22. A second player on the device gets none of the first one's progress, and the first finds theirs again. Things earned while signed out go to the last player, and things earned before the platform says who is there go to whoever it says, or to nobody if that is a guest.
23. The first sign-in after an update sends what the device's record already holds.
24. `Later` waits longer each time and starts over on return to the foreground; `Refused` is logged once and not retried in that session.
25. A worse score is still sent while online; of those that wait only the best of each table is kept, by that table's own order.
26. No signal, state, save, replay, log or document holds a name, a row's text or the platform's player id.
27. `busy` ends for every outcome, when the provider stops answering, and after a load; `covered` ends when the provider goes away.
28. Watching a `Shell` run again reports nothing, to the provider or to the device's record.
29. An unreadable or unknown message from a social bridge changes nothing and is logged once.
30. A generated project for a game with neither service is byte for byte the one from before; each service adds only its own lines.
31. With a catalog, `use:` and `keep:` purchases recorded from Kotlin's messages go through the ledger with rule 11's guarantees. An old consumable purchase that is delivered again during a new buy does not end it.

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
| **E1: leaderboards, achievements and friends, for any provider** | | |
| GS-1 | This contract | docs only |
| GS-2 | `Link` and `Retry` move to `services`; `Service::report` | none |
| GS-3 | `Shell` reports nothing while a run is watched again | none |
| GS-4 | `game::social`, `Game::SOCIAL` | none |
| GS-5 | `social`: what each player on a device has earned | `--allow-new-member social` |
| GS-6 | That document in a slot of its own | none |
| GS-7 | The backend trait; names and scores for the screen | none |
| GS-8 | `SocialService` answers a game | none |
| GS-9 | `SocialService` sends what was earned | none |
| GS-10 | The bridge messages | none |
| GS-11 | `TestSocial` | protected edit to the `social` manifest |
| GS-12 | `social::conformance` | none |
| GS-13 | The runners host it; `Play::social`, `GameEntry::social` | protected edits to the `linterna`, `runtime` and `web` manifests |
| **E2: Game Center** | | |
| GS-14 | `apple_services` can load a second class; `social::on_device()` on Apple systems | protected edits to the `apple_services` and `linterna` manifests |
| GS-15 | The Swift file, the entitlement and the ids in the generated projects | none |
| **C: Google Play** (was HS-16 and HS-17) | | |
| GS-16 | The catalog message; an old consumable does not end a new buy | none |
| GS-17 | `LinternaStore.kt` and its lines in the generated project | none |
| GS-18 | `services::Mail`; `android_native` carries messages; `store::on_device()` on Android | protected edit to the `android_native` manifest |
| **E3: Play Games** | | |
| GS-19 | `LinternaPlayGames.kt` and its lines in the generated project | none |
| GS-20 | `social::on_device()` on Android; a game's lists as JSON | none |
| GS-21 | `cargo xtask social` | none |
| GS-22 | `cargo xtask store` lists Play Console too | none |
| GS-23 | The guide, the owner's setup list and the known gaps | docs only |
| GS-24 | What compiling the Kotlin showed | docs only |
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

For the 2026-12-25 extension, read that day:

- Apple: the GameKit headers in Xcode 27.1, [authenticating a player](https://developer.apple.com/documentation/gamekit/authenticating-a-player), [creating challenges from leaderboards](https://developer.apple.com/documentation/gamekit/creating-engaging-challenges-from-leaderboards), [friends](https://developer.apple.com/documentation/gamekit/connecting-players-with-their-friends-in-your-game), [scoped ids](https://developer.apple.com/documentation/gamekit/protecting-the-player-s-privacy-using-scoped-identifiers), [Game Center in App Store Connect](https://developer.apple.com/help/app-store-connect/configure-game-center/overview-of-testing-game-center)
- Google: [Play Games sign-in](https://developer.android.com/games/pgs/android/android-signin), [leaderboards](https://developer.android.com/games/pgs/leaderboards), [achievements](https://developer.android.com/games/pgs/achievements), [friends](https://developer.android.com/games/pgs/android/friends), [setup](https://developer.android.com/games/pgs/console/setup), [terms](https://developer.android.com/games/pgs/terms), [Billing 9 migration](https://developer.android.com/google/play/billing/migrate-gpblv9), [subscriptions](https://developer.android.com/google/play/billing/subscriptions)

Neither platform documents these, so they need a device: what Game Center's handler does offline and after repeated refusals, whether `submitScore` throws offline, how soon `GKLocalPlayer` shows a change of account after a return, whether `.friendsOnly` opens the friends dialog, and what `signIn()` answers offline or with a wrong certificate.

## Review notes

- Round 1 (fresh adversarial subagent given this file and the repository, verdict "revise", 13 findings, all taken): `Shell` games lost purchases at the title screen and could replay a Buy (rules 9 and 10, HS-4); consumables moved from a count the game subtracts from to a balance the ledger keeps (rules 17 and 18); online matches ignore requests (rule 8); `waiting` cannot stick after a load, and `ready()` was added (rule 3); the event and signal kinds are now listed, which also removed a 48-product limit; web entries take functions, and the web can use custom services; the ledger is named per game; a link code has a prompt of its own; the pretend store has a web switch; steps split and flags added; `game::store` renamed `game::purchases`, since that name is taken.
- Not verified by anyone yet: loading the Swift framework at run time (HS-11), and whether purchase sheets pause the app on a device.
- While building lane A: a signal kind says whether it is news, state or a status, so no list of state kinds is needed and `Shell` passes on custom services too; the host repeats state from its own `SignalBook`, so a service no longer has a `started` method.
- A store backend answers `Finish` with `Finished`, which rule 12 needs and the first version left out. `Buy` has no player tag until accounts exist (HS-18). A purchase that cannot be written to the ledger is given to the game but not finished, so the store delivers it again rather than the player losing it.
- Extension of 2026-12-25, round 1 (fresh adversarial subagent, verdict "revise", 13 findings, all taken except that an untouched `Social` is hashed like an untouched `Purchases`): each thing sent names its player; Google's "not owned" is checked before a purchase counts as refunded; subscriptions change with time proration, since charging the difference fails for a cheaper one; progress is written at once; a send without an answer is retried; boards must keep the best score; `covered` rests on a screen the game can see close; no reason or unreadable message can carry a name into the log; Play Games starts in an `Application` class.
- Extension of 2026-12-25, round 2 (a new subagent, verdict "revise", 8 findings, all taken): an old consumable delivered again no longer ends a new buy as purchased; what is earned before the platform says who is there waits for its answer; a player without a lasting id gets nobody else's things and nobody gets theirs; a damaged document does not start from the device's record again; a player with something unsent is never dropped; one thing that keeps failing holds nothing else back; two of Google's achievement answers and two of its error codes were given a meaning; purchases are asked for only of the kinds a game sells.
- Extension of 2026-12-25, round 3 (a new subagent, verdict "build", 5 findings, all taken): Game Center answers every `Start`; what a guest earned while the platform was being asked is dropped; suspended Google subscriptions count as held, so that nobody pays for two of a group; a finished achievement is always sent as its full target; a score is also merged into a better one that waits.
