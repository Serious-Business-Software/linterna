use super::{ROWS, Reach, SocialService};
use crate::SocialAnswer;
use game::social::{Asked, SocialOutcome};

impl SocialService {
    /// Takes in every answer that has arrived.
    pub(super) fn listen(&mut self) {
        while let Some(answer) = self.backend.poll() {
            // One that says so without end is heard once a tick.
            let gone = matches!(answer, SocialAnswer::Unavailable(_));
            self.hear(answer);
            if gone {
                break;
            }
        }
    }

    fn hear(&mut self, answer: SocialAnswer) {
        match answer {
            SocialAnswer::Player(player) => {
                self.reach = Reach::Known;
                let key = |p: &Option<crate::Player>| p.as_ref().map(|p| p.key.clone());
                if key(&self.player) != key(&player) {
                    self.drop_list();
                }
                self.player = player;
            }
            SocialAnswer::Guest => {
                (self.reach, self.player) = (Reach::Known, None);
                self.drop_list();
            }
            SocialAnswer::Sent { .. } => {}
            SocialAnswer::Listed { ticket, rows } => {
                let outcome = rows.as_ref().err().copied();
                let outcome = outcome.unwrap_or(SocialOutcome::Done);
                if ticket == self.lists && self.ended(Asked::Load, outcome) {
                    self.rows = rows.into_iter().flatten().take(ROWS).collect();
                }
            }
            SocialAnswer::Covered(covered) => self.covered = covered,
            SocialAnswer::Ended { asked, outcome } => {
                self.ended(asked, outcome);
            }
            SocialAnswer::Unavailable(why) => {
                self.reach = Reach::Unavailable;
                (self.player, self.covered) = (None, false);
                self.rows.clear();
                if let Some((asked, _)) = self.current {
                    self.ended(asked, SocialOutcome::Unavailable);
                }
                self.log(why);
            }
            SocialAnswer::Unknown(what) => {
                self.log(format!("a message this engine can't read: {what}"));
            }
        }
    }

    /// A list belongs to the player who asked for it, and so does one that has not come yet.
    fn drop_list(&mut self) {
        self.rows.clear();
        self.ended(Asked::Load, SocialOutcome::Failed);
    }

    /// Ends what the game asked for. False when it was not waiting for that any more.
    fn ended(&mut self, asked: Asked, outcome: SocialOutcome) -> bool {
        let waited = matches!(self.current, Some((current, _)) if current == asked);
        if waited {
            self.current = None;
        }
        if waited || asked == Asked::Show {
            self.tell(asked, outcome);
        }
        waited
    }
}
