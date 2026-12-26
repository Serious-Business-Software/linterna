//! Leaderboards, achievements and friends on the player's platform, such as Game Center or Google Play Games (HS).
//!
//! A game sets [`Game::SOCIAL`](crate::Game::SOCIAL) and keeps reporting with `ctx.unlock`, `ctx.progress` and
//! `ctx.submit_score`: the host passes the reports on. [`Social`] is for the rest: signing in, the platform's own
//! screens, and lists of scores and friends. Other people's names and scores are text for the screen only
//! ([`row_name`] and its siblings), so a tick, a save or a replay never holds them.

use crate::prelude::*;
use crate::widget::TextRef;
use crate::{Inputs, SignalKind, StateHasher, TickCtx};
use serde::{Deserialize, Serialize};

/// The request [`Social::sign_in`] makes.
pub const SIGN_IN: &str = "ask.social.sign_in";
/// The request [`Social::show`] makes: `value` is the [`Screen::code`] and `id` its table.
pub const SHOW: &str = "ask.social.show";
/// The request [`Social::load`] makes: `value` is the [`List::code`] and `id` its table.
pub const LOAD: &str = "ask.social.load";

/// 0 starting, 1 signed out, 2 signed in, 3 unavailable.
pub const STATUS: SignalKind = SignalKind::status("social.status");
/// 1 while a sign-in or a load is under way.
pub const BUSY: SignalKind = SignalKind::state("social.busy");
/// 1 while a screen of the platform is over the game.
pub const COVERED: SignalKind = SignalKind::state("social.covered");
/// How many rows of a list the screen can show.
pub const ROWS: SignalKind = SignalKind::state("social.rows");
/// The player's own row plus 1, or 0.
pub const YOU: SignalKind = SignalKind::state("social.you");
/// `id` is [`Asked::code`] and the value [`SocialOutcome::code`].
pub const RESULT: SignalKind = SignalKind::once("social.result");

/// The key of the name in a row; `id` is the row.
pub const ROW_NAME: &str = "social.row.name";
/// The key of the place in a row, as the platform writes it; `id` is the row.
pub const ROW_RANK: &str = "social.row.rank";
/// The key of the score in a row, as the platform writes it; `id` is the row.
pub const ROW_SCORE: &str = "social.row.score";
/// The key of the name of the player who is signed in.
pub const PLAYER_NAME: &str = "social.name";

const SIGNED_OUT: u8 = 1;
const SIGNED_IN: u8 = 2;
const UNAVAILABLE: u8 = 3;

/// One of the platform's own screens. A table is its index in `Game::score_tables`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// Every leaderboard.
    Boards,
    /// One leaderboard.
    Board(u32),
    Achievements,
    /// The player's friends, where the platform has such a screen.
    Friends,
}

impl Screen {
    /// The numbers a [`SHOW`] request carries: the table and which screen. Part of the event format.
    pub fn code(self) -> (u32, i32) {
        match self {
            Screen::Boards => (0, 1),
            Screen::Board(table) => (table, 2),
            Screen::Achievements => (0, 3),
            Screen::Friends => (0, 4),
        }
    }

    /// The screen with this [`Screen::code`].
    pub fn from_code(table: u32, code: i32) -> Option<Screen> {
        let all = [
            Screen::Boards,
            Screen::Board(table),
            Screen::Achievements,
            Screen::Friends,
        ];
        all.into_iter().find(|s| s.code().1 == code)
    }
}

/// What [`Social::load`] brings to the screen, at most 25 rows. A table is its index in `Game::score_tables`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    /// The best scores of everyone.
    Top(u32),
    /// The scores just above and below the player's.
    Around(u32),
    /// The best scores of the player's friends.
    Friends(u32),
    /// The player's friends, by name.
    FriendList,
}

impl List {
    /// The numbers a [`LOAD`] request carries: the table and which list. Part of the event format.
    pub fn code(self) -> (u32, i32) {
        match self {
            List::Top(table) => (table, 1),
            List::Around(table) => (table, 2),
            List::Friends(table) => (table, 3),
            List::FriendList => (0, 4),
        }
    }

    /// The list with this [`List::code`].
    pub fn from_code(table: u32, code: i32) -> Option<List> {
        let all = [
            List::Top(table),
            List::Around(table),
            List::Friends(table),
            List::FriendList,
        ];
        all.into_iter().find(|l| l.code().1 == code)
    }
}

/// What a [`SocialResult`] answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Asked {
    SignIn,
    Show,
    Load,
}

impl Asked {
    /// The `id` of a [`RESULT`] signal, from 1. Part of the replay format.
    pub fn code(self) -> u32 {
        self as u32 + 1
    }

    fn from_code(code: u32) -> Option<Asked> {
        let all = [Asked::SignIn, Asked::Show, Asked::Load];
        all.into_iter().find(|a| a.code() == code)
    }
}

/// How something asked of the platform ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SocialOutcome {
    /// Signed in, the screen is up, or the rows are there.
    Done,
    /// The player changed their mind. Nothing needs saying.
    Cancelled,
    /// The player, a parent or the device's owner does not allow it, such as reading friends.
    Denied,
    /// The platform lets no game ask any more: the player can sign in from the device's settings.
    InSettings,
    Failed,
    /// This platform has no such thing, or it cannot be reached.
    Unavailable,
}

impl SocialOutcome {
    const ALL: [SocialOutcome; 6] = [
        SocialOutcome::Done,
        SocialOutcome::Cancelled,
        SocialOutcome::Denied,
        SocialOutcome::InSettings,
        SocialOutcome::Failed,
        SocialOutcome::Unavailable,
    ];

    /// The number a [`RESULT`] signal carries, from 1. Part of the replay format.
    pub fn code(self) -> i64 {
        self as i64 + 1
    }

    /// The outcome with this [`SocialOutcome::code`].
    pub fn from_code(code: i64) -> Option<SocialOutcome> {
        SocialOutcome::ALL.into_iter().find(|o| o.code() == code)
    }
}

/// The answer to [`Social::sign_in`], [`Social::show`] or [`Social::load`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocialResult {
    pub asked: Asked,
    pub outcome: SocialOutcome,
}

/// The player's platform as a game sees it. Keep one in the game's state, call [`Social::update`] once at the start
/// of each tick, and save and hash it with the rest ([`Social::hash_into`]). It hears nothing unless the game sets
/// [`Game::SOCIAL`](crate::Game::SOCIAL).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Social {
    status: u8,
    online: bool,
    busy: bool,
    covered: bool,
    rows: u32,
    you: u32,
    result: Option<SocialResult>,
}

impl Social {
    /// Takes in this tick's signal, if it is about the platform.
    pub fn update(&mut self, inputs: &Inputs) {
        self.result = None;
        self.online = inputs.net.is_some();
        let Some(signal) = inputs.signal else { return };
        let count = u32::try_from(signal.value.max(0)).unwrap_or(u32::MAX);
        match signal.kind {
            STATUS => self.status = count.min(u32::from(UNAVAILABLE)) as u8,
            BUSY => self.busy = count != 0,
            COVERED => self.covered = count != 0,
            ROWS => self.rows = count,
            YOU => self.you = count,
            RESULT => {
                let asked = Asked::from_code(signal.id);
                let outcome = SocialOutcome::from_code(signal.value);
                self.result = asked
                    .zip(outcome)
                    .map(|(asked, outcome)| SocialResult { asked, outcome });
            }
            _ => {}
        }
    }

    /// Whether the platform has said how things stand since the session started or a save was loaded.
    pub fn ready(&self) -> bool {
        self.status != 0
    }

    /// Whether this device has a platform to sign in to, so its buttons can be shown. False in an online match.
    pub fn available(&self) -> bool {
        matches!(self.status, SIGNED_OUT | SIGNED_IN) && !self.online
    }

    /// Whether the player is signed in. False in an online match. Scores and achievements are kept and sent later
    /// when they are not, so a game never needs to wait for this.
    pub fn signed_in(&self) -> bool {
        self.status == SIGNED_IN && !self.online
    }

    /// Asks the player to sign in; call it only when they press a button, since the platform already asks at launch
    /// in its own way. Does nothing when they are signed in, or while the platform is unavailable or
    /// [`busy`](Social::busy).
    pub fn sign_in(&mut self, ctx: &mut TickCtx) {
        if self.available() && !self.signed_in() && !self.busy {
            self.busy = true;
            ctx.ask(SIGN_IN, 0, 0);
        }
    }

    /// Opens one of the platform's own screens over the game. Does nothing unless the player is signed in and none
    /// is up.
    pub fn show(&mut self, ctx: &mut TickCtx, screen: Screen) {
        if self.signed_in() && !self.covered {
            let (table, code) = screen.code();
            ctx.ask(SHOW, table, code);
        }
    }

    /// Fetches a list for the game to draw itself. The first list with friends in it may make the platform ask the
    /// player for permission, so call it only when they press a button. Does nothing unless the player is signed in
    /// and nothing else is under way.
    pub fn load(&mut self, ctx: &mut TickCtx, list: List) {
        if self.signed_in() && !self.busy {
            self.busy = true;
            let (table, code) = list.code();
            ctx.ask(LOAD, table, code);
        }
    }

    /// Whether a sign-in or a load is under way.
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// Whether a screen of the platform is over the game, which should stand still meanwhile.
    pub fn covered(&self) -> bool {
        self.covered
    }

    /// How many rows the last [`load`](Social::load) brought; [`row_name`] and its siblings show them.
    pub fn rows(&self) -> u32 {
        self.rows
    }

    /// Which row is the player's own, if one is.
    pub fn you(&self) -> Option<u32> {
        self.you.checked_sub(1)
    }

    /// The answer that arrived this tick, after the state it changed.
    pub fn result(&self) -> Option<SocialResult> {
        self.result
    }

    /// Adds everything the game can read here to its state hash.
    pub fn hash_into(&self, h: &mut StateHasher) {
        let flags = [self.online, self.busy, self.covered];
        let bits = flags.iter().fold(0, |bits, &f| bits << 1 | u32::from(f));
        h.write_u32(u32::from(self.status) | bits << 8);
        h.write_u32(self.rows);
        h.write_u32(self.you);
        if let Some(result) = self.result {
            h.write_u32(result.asked.code());
            h.write_u32(result.outcome.code() as u32);
        }
    }
}

/// The name in row `row` of the last list, for a widget. Empty until there is one. Tests, captures and replays, which
/// have no platform, show a made-up name.
pub fn row_name(row: u32) -> TextRef {
    text(ROW_NAME, row, format!("Player {}", row.saturating_add(1)))
}

/// The place in row `row`, as the platform writes it.
pub fn row_rank(row: u32) -> TextRef {
    text(ROW_RANK, row, (row.saturating_add(1)).to_string())
}

/// The score in row `row`, as the platform writes it.
pub fn row_score(row: u32) -> TextRef {
    text(ROW_SCORE, row, "1,000".into())
}

/// The name of the player who is signed in.
pub fn player_name() -> TextRef {
    text(PLAYER_NAME, 0, "Player".into())
}

fn text(key: &'static str, id: u32, test: String) -> TextRef {
    TextRef::Service {
        key,
        id,
        test,
        meanwhile: String::new(),
    }
}
