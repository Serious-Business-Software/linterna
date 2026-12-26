//! The platform whose other half is platform code: Swift on Apple devices and Kotlin on Android. Both sides exchange
//! one line of JSON for each request and answer, so the logic stays here, where recorded messages test it.

use crate::{
    Delivery, Listing, Page, Player, Row, SocialAnswer, SocialBackend, SocialRequest, Unsent,
};
use game::social::{Asked, SocialOutcome};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use services::Link;

/// A [`SocialBackend`] that talks to platform code over a [`Link`].
pub struct BridgeSocial<L>(L);

impl<L: Link> BridgeSocial<L> {
    pub fn new(link: L) -> BridgeSocial<L> {
        BridgeSocial(link)
    }
}

impl<L: Link> SocialBackend for BridgeSocial<L> {
    fn id(&self) -> String {
        self.0.name().into()
    }

    fn begin(&mut self, request: SocialRequest) {
        // Writing these can't fail: they hold only strings, numbers and flags.
        if let Ok(message) = serde_json::to_string(&Request::from(&request)) {
            self.0.send(message);
        }
    }

    fn poll(&mut self) -> Option<SocialAnswer> {
        self.0.receive().map(|message| read(&message))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Request<'a> {
    Start,
    SignIn,
    Achievement {
        ticket: u32,
        player: &'a str,
        id: &'a str,
        progress: u32,
        target: u32,
        done: bool,
    },
    Score {
        ticket: u32,
        player: &'a str,
        table: &'a str,
        score: i32,
    },
    Show {
        screen: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        table: Option<&'a str>,
    },
    Load {
        ticket: u32,
        list: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        table: Option<&'a str>,
    },
}

impl<'a> From<&'a SocialRequest> for Request<'a> {
    fn from(request: &'a SocialRequest) -> Request<'a> {
        match request {
            SocialRequest::Start => Request::Start,
            SocialRequest::SignIn => Request::SignIn,
            SocialRequest::Send {
                ticket,
                player,
                unsent,
            } => match unsent {
                Unsent::Achievement {
                    id,
                    progress,
                    target,
                    done,
                } => Request::Achievement {
                    ticket: *ticket,
                    player,
                    id,
                    progress: *progress,
                    target: *target,
                    done: *done,
                },
                Unsent::Score { table, score } => Request::Score {
                    ticket: *ticket,
                    player,
                    table,
                    score: *score,
                },
            },
            SocialRequest::Show(page) => {
                let (screen, table) = match page {
                    Page::Boards => ("boards", None),
                    Page::Board(table) => ("board", Some(table.as_str())),
                    Page::Achievements => ("achievements", None),
                    Page::Friends => ("friends", None),
                };
                Request::Show { screen, table }
            }
            SocialRequest::Load { ticket, listing } => {
                let (list, table) = match listing {
                    Listing::Top(table) => ("top", Some(table.as_str())),
                    Listing::Around(table) => ("around", Some(table.as_str())),
                    Listing::Friends(table) => ("friends", Some(table.as_str())),
                    Listing::FriendList => ("friend_list", None),
                };
                Request::Load {
                    ticket: *ticket,
                    list,
                    table,
                }
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Answer {
    SignedOut,
    Guest,
    Player { key: String, name: String },
    Taken(u32),
    Later { ticket: u32, why: String },
    Refused { ticket: u32, why: String },
    Rows { ticket: u32, rows: Vec<Line> },
    NoRows { ticket: u32, outcome: Ending },
    Covered(bool),
    Ended { asked: What, outcome: Ending },
    Unavailable(String),
}

#[derive(Deserialize)]
struct Line {
    #[serde(default)]
    rank: String,
    name: String,
    #[serde(default)]
    score: String,
    #[serde(default)]
    you: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum What {
    SignIn,
    Show,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Ending {
    Done,
    Cancelled,
    Denied,
    InSettings,
    Failed,
    Unavailable,
}

impl From<Ending> for SocialOutcome {
    fn from(ending: Ending) -> SocialOutcome {
        match ending {
            Ending::Done => SocialOutcome::Done,
            Ending::Cancelled => SocialOutcome::Cancelled,
            Ending::Denied => SocialOutcome::Denied,
            Ending::InSettings => SocialOutcome::InSettings,
            Ending::Failed => SocialOutcome::Failed,
            Ending::Unavailable => SocialOutcome::Unavailable,
        }
    }
}

/// What `message` says. Newer platform code may say more than this engine knows, so one that can't be read changes
/// nothing. Only its first key is passed on, since the rest may hold a name or a player's id.
fn read(message: &str) -> SocialAnswer {
    let value: Value = serde_json::from_str(message).unwrap_or_default();
    let key = match &value {
        Value::Object(fields) => fields.keys().next().cloned(),
        _ => None,
    };
    let Ok(answer) = serde_json::from_value(value) else {
        return SocialAnswer::Unknown(key.unwrap_or_else(|| "not an object".into()));
    };
    let sent = |ticket, delivery| SocialAnswer::Sent { ticket, delivery };
    match answer {
        Answer::SignedOut => SocialAnswer::Player(None),
        Answer::Guest => SocialAnswer::Guest,
        Answer::Player { key, name } => SocialAnswer::Player(Some(Player { key, name })),
        Answer::Taken(ticket) => sent(ticket, Delivery::Taken),
        Answer::Later { ticket, why } => sent(ticket, Delivery::Later(why)),
        Answer::Refused { ticket, why } => sent(ticket, Delivery::Refused(why)),
        Answer::Rows { ticket, rows } => {
            let row = |l: Line| Row {
                rank: l.rank,
                name: l.name,
                score: l.score,
                you: l.you,
            };
            let rows = Ok(rows.into_iter().map(row).collect());
            SocialAnswer::Listed { ticket, rows }
        }
        Answer::NoRows { ticket, outcome } => {
            let rows = Err(outcome.into());
            SocialAnswer::Listed { ticket, rows }
        }
        Answer::Covered(covered) => SocialAnswer::Covered(covered),
        Answer::Ended { asked, outcome } => SocialAnswer::Ended {
            asked: match asked {
                What::SignIn => Asked::SignIn,
                What::Show => Asked::Show,
            },
            outcome: outcome.into(),
        },
        Answer::Unavailable(why) => SocialAnswer::Unavailable(why),
    }
}
