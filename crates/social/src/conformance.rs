//! What every [`SocialBackend`] must keep to. An adapter's own test calls [`check`]; for a real platform, that is a
//! run by hand on a device, with a player who may appear on its boards.

use crate::{Delivery, Listing, Player, SocialAnswer, SocialBackend, SocialRequest, Unsent};
use game::social::Asked;
use std::time::{Duration, Instant};

/// Runs every rule, or returns the first one broken. `open` starts a session of the same player, who must be signed
/// in: it is called again to see what a restarted game hears. `achievement` and `table` are ids the platform knows;
/// this gives the player the achievement and enters `score`. An answer may take `patience`.
pub fn check<B: SocialBackend>(
    achievement: &str,
    table: &str,
    score: i32,
    patience: Duration,
    mut open: impl FnMut() -> B,
) -> Result<(), String> {
    let (_, player) = Session::start(open(), patience)?;
    let (mut session, again) = Session::start(open(), patience)?;
    if player.key != again.key || player.key.is_empty() {
        return Err("a player must have the same key after a restart".into());
    }
    session.backend.begin(SocialRequest::Start);
    if session.player()?.key != player.key {
        return Err("a second Start must say the same player again".into());
    }

    let achieved = |id: &str| Unsent::Achievement {
        id: id.into(),
        progress: 1,
        target: 1,
        done: true,
    };
    let scored = |table: &str| Unsent::Score {
        table: table.into(),
        score,
    };
    let key = player.key.as_str();
    for unsent in [achieved(achievement), scored(table)] {
        if !matches!(
            session.send("someone else", unsent.clone())?,
            Delivery::Later(_)
        ) {
            return Err("what another player earned must wait".into());
        }
        for _ in 0..2 {
            let delivery = session.send(key, unsent.clone())?;
            if delivery != Delivery::Taken {
                return Err(format!("{unsent:?} must be Taken, not {delivery:?}"));
            }
        }
    }
    for unknown in [achieved("no-such-id"), scored("no-such-id")] {
        if !matches!(session.send(key, unknown)?, Delivery::Refused(_)) {
            return Err("an id the platform does not know must be Refused".into());
        }
    }

    for listing in [Listing::Top(table.into()), Listing::Friends(table.into())] {
        session.tickets += 1;
        let ticket = session.tickets;
        session
            .backend
            .begin(SocialRequest::Load { ticket, listing });
        session.wait("a Load must be answered with its ticket", |answer| {
            matches!(answer, SocialAnswer::Listed { ticket: t, .. } if *t == ticket).then_some(())
        })?;
    }
    session.backend.begin(SocialRequest::SignIn);
    session.wait("a SignIn must end", |answer| {
        let asked = Asked::SignIn;
        matches!(answer, SocialAnswer::Ended { asked: a, .. } if *a == asked).then_some(())
    })
}

struct Session<B> {
    backend: B,
    patience: Duration,
    tickets: u32,
}

impl<B: SocialBackend> Session<B> {
    fn start(backend: B, patience: Duration) -> Result<(Self, Player), String> {
        let mut session = Session {
            backend,
            patience,
            tickets: 0,
        };
        session.backend.begin(SocialRequest::Start);
        let player = session.player()?;
        Ok((session, player))
    }

    fn player(&mut self) -> Result<Player, String> {
        let rule = "Start must be answered with the player, who must be signed in";
        self.wait(rule, |answer| match answer {
            SocialAnswer::Player(player) => player.clone(),
            _ => None,
        })
    }

    fn send(&mut self, player: &str, unsent: Unsent) -> Result<Delivery, String> {
        self.tickets += 1;
        let ticket = self.tickets;
        self.backend.begin(SocialRequest::Send {
            ticket,
            player: player.into(),
            unsent,
        });
        let rule = "every Send must be answered with its ticket";
        self.wait(rule, |answer| match answer {
            SocialAnswer::Sent {
                ticket: t,
                delivery,
            } if *t == ticket => Some(delivery.clone()),
            _ => None,
        })
    }

    /// The first answer `find` accepts, or the `rule` that is broken when none comes in time.
    fn wait<T>(
        &mut self,
        rule: &str,
        find: impl Fn(&SocialAnswer) -> Option<T>,
    ) -> Result<T, String> {
        let since = Instant::now();
        while since.elapsed() < self.patience {
            match self.backend.poll() {
                Some(answer) => {
                    if let Some(found) = find(&answer) {
                        return Ok(found);
                    }
                }
                None => std::thread::sleep(Duration::from_millis(1)),
            }
        }
        Err(rule.into())
    }
}
