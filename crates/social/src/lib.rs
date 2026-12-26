#![forbid(unsafe_code)]
//! Leaderboards, achievements and friends for Linterna games (HS). A game sets `Game::SOCIAL` and reports as it always
//! did; this crate is the host's side. [`SocialService`] answers the game, [`Earned`] remembers what each player on
//! this device earned and what their platform still has to be sent, and a [`SocialBackend`] talks to one platform,
//! such as Game Center.

pub mod bridge;
pub mod conformance;
mod earned;
mod outbox;
mod service;
#[cfg(any(debug_assertions, feature = "test-social"))]
mod test_social;

pub use earned::{Earned, Unsent};
pub use service::SocialService;
#[cfg(any(debug_assertions, feature = "test-social"))]
pub use test_social::TestSocial;

use game::social::{Asked, SocialOutcome};
use services::Sheet;

/// Where scores and achievements go: Game Center, Google Play Games or a pretend platform. Neither
/// [`SocialBackend::begin`] nor [`SocialBackend::poll`] may block; an answer comes from `poll` whenever it is ready,
/// asked for or not. Every id is the game's own: the adapter turns it into the platform's.
pub trait SocialBackend: Send {
    /// Names the platform, such as `game-center`; never a secret.
    fn id(&self) -> String;
    fn begin(&mut self, request: SocialRequest);
    fn poll(&mut self) -> Option<SocialAnswer>;

    /// A question for the engine to draw over the game, for a platform with no screen of its own.
    fn sheet(&self) -> Option<Sheet> {
        None
    }

    /// The player pressed the button at `choice` in [`SocialBackend::sheet`].
    fn choose(&mut self, choice: usize) {
        let _ = choice;
    }
}

/// What the engine asks of a platform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocialRequest {
    /// Sign in the way the platform does when a game starts. Answered with [`SocialAnswer::Player`]. Asked again on
    /// each return to the foreground, when it shows nothing and only says again who is signed in.
    Start,
    /// The player pressed the game's button. Answered with [`SocialAnswer::Player`] if that changed, and always with
    /// [`SocialAnswer::Ended`].
    SignIn,
    /// Take one thing the player with this key earned. Answered with [`SocialAnswer::Sent`] and the same ticket:
    /// [`Delivery::Later`] when somebody else is signed in at the moment the platform would be called.
    Send {
        ticket: u32,
        player: String,
        unsent: Unsent,
    },
    /// Open one of the platform's screens. Answered with [`SocialAnswer::Ended`], and [`SocialAnswer::Covered`] while
    /// it is up.
    Show(Page),
    /// Fetch a list. Answered with [`SocialAnswer::Listed`] and the same ticket.
    Load { ticket: u32, listing: Listing },
}

/// `game::social::Screen` with the table's id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Boards,
    Board(String),
    Achievements,
    Friends,
}

/// `game::social::List` with the table's id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listing {
    Top(String),
    Around(String),
    Friends(String),
    FriendList,
}

/// What a platform says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocialAnswer {
    /// Who is signed in now, or nobody. Said again whenever it changes.
    Player(Option<Player>),
    /// Somebody is signed in, but the platform will not know them again, so nothing can be kept for them.
    Guest,
    Sent {
        ticket: u32,
        delivery: Delivery,
    },
    /// The list that was asked for with this ticket, best first, or why there is none. At most 25 rows are shown.
    Listed {
        ticket: u32,
        rows: Result<Vec<Row>, SocialOutcome>,
    },
    /// Whether a screen of the platform is over the game. Never said by an adapter that can't tell when it closes.
    Covered(bool),
    /// A sign-in or a screen has ended.
    Ended {
        asked: Asked,
        outcome: SocialOutcome,
    },
    /// The platform cannot be used now, and why, for the developer's log.
    Unavailable(String),
    /// Something this engine does not understand, for the developer's log. It changes nothing.
    Unknown(String),
}

/// What became of one thing that was sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Delivery {
    /// The platform has it, so it need not be sent again.
    Taken,
    /// It may work later, such as without a network now. Why is a code or a fixed phrase for the developer's log.
    Later(String),
    /// It can't work until the game or its setup is changed, such as an id the platform does not know.
    Refused(String),
}

/// The player who is signed in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    /// The platform's lasting id for this player in this game. It is never kept as it is, shown or logged.
    pub key: String,
    /// The name for the screen.
    pub name: String,
}

/// One line of a list, as the platform writes it. For the screen only.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub rank: String,
    pub name: String,
    pub score: String,
    /// Whether it is the player's own.
    pub you: bool,
}

impl SocialBackend for Box<dyn SocialBackend> {
    fn id(&self) -> String {
        (**self).id()
    }

    fn begin(&mut self, request: SocialRequest) {
        (**self).begin(request);
    }

    fn poll(&mut self) -> Option<SocialAnswer> {
        (**self).poll()
    }

    fn sheet(&self) -> Option<Sheet> {
        (**self).sheet()
    }

    fn choose(&mut self, choice: usize) {
        (**self).choose(choice);
    }
}

/// The platform of a build that has none: everything is unavailable.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoSocial;

impl SocialBackend for NoSocial {
    fn id(&self) -> String {
        "none".into()
    }

    fn begin(&mut self, _: SocialRequest) {}

    fn poll(&mut self) -> Option<SocialAnswer> {
        Some(SocialAnswer::Unavailable(
            "this build has no leaderboards".into(),
        ))
    }
}

/// The pretend platform, or none in an optimized build without the `test-social` feature.
pub fn pretend(
    achievements: &'static [game::progress::Achievement],
    tables: &'static [game::progress::ScoreTable],
) -> Box<dyn SocialBackend> {
    #[cfg(any(debug_assertions, feature = "test-social"))]
    return Box::new(TestSocial::new(achievements, tables));
    #[cfg(not(any(debug_assertions, feature = "test-social")))]
    {
        let _ = (achievements, tables);
        Box::new(NoSocial)
    }
}
