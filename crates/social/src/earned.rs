use game::progress::{Achievement, Report, ScoreTable};
use game::save::{SaveStore, seal, sealed_hash};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// The slot of the device's own record, which hosts keep (`runtime::progress::PROGRESS_SLOT`).
const RECORD_SLOT: &str = "linterna-progress";
/// How many players of one device are remembered.
const PLAYERS: usize = 8;

/// One thing the platform still has to be sent.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Unsent {
    /// How far an achievement has come, never an amount to add. One without a target has a target of 1.
    Achievement {
        id: String,
        progress: u32,
        target: u32,
        done: bool,
    },
    Score {
        table: String,
        score: i32,
    },
}

impl Unsent {
    /// Which achievement or table it is about, whatever its value.
    pub(crate) fn name(&self) -> String {
        match self {
            Unsent::Achievement { id, .. } => format!("achievement {id}"),
            Unsent::Score { table, .. } => format!("table {table}"),
        }
    }

    /// False for an achievement on its way.
    pub(crate) fn finished(&self) -> bool {
        !matches!(self, Unsent::Achievement { done: false, .. })
    }
}

/// What each player on this device has earned, and how much of it their platform has taken. It is kept in a slot of
/// its own, so that nothing earned offline is lost and no player gets what another one earned.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Earned {
    /// The player who is signed in, or was last, comes first.
    players: Vec<Tally>,
    /// What waits until the platform says whose it is.
    unassigned: Tally,
    /// What waited already when the platform was last asked. None once a player has it.
    #[serde(skip)]
    before: Option<Tally>,
    #[serde(skip)]
    whose: Whose,
}

/// Whose the things earned now are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Whose {
    #[default]
    Unknown,
    /// The first player's.
    First,
    /// Nobody's that can be told apart from others.
    Nobody,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Tally {
    /// A hash of the platform's id, so that the id is in no file. Empty for what waits.
    player: String,
    achievements: BTreeMap<String, Goal>,
    /// The best score of each table that was not sent yet, and whether lower is better in it.
    scores: BTreeMap<String, (i32, bool)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Goal {
    progress: u32,
    /// How much of the progress was added, which counts on top of what a player has when it becomes theirs.
    added: u32,
    done: bool,
    /// What the platform has taken of both.
    sent: u32,
    sent_done: bool,
}

impl Tally {
    fn has_unsent(&self) -> bool {
        !self.scores.is_empty() || self.achievements.values().any(Goal::has_news)
    }

    /// Adds what was earned before it was known whose it is.
    fn take_in(&mut self, waited: Tally) {
        for (id, new) in waited.achievements {
            let goal = self.achievements.entry(id).or_default();
            let least = goal.progress.max(new.progress.saturating_sub(new.added));
            goal.progress = least.saturating_add(new.added);
            goal.done |= new.done;
        }
        for (table, (score, lower)) in waited.scores {
            self.score(&table, score, lower);
        }
    }

    /// Notes a score if no better one of its table waits already.
    fn score(&mut self, table: &str, score: i32, lower: bool) -> bool {
        let better = |&(old, _): &(i32, bool)| if lower { score < old } else { score > old };
        let news = self.scores.get(table).is_none_or(better);
        if news {
            self.scores.insert(table.into(), (score, lower));
        }
        news
    }
}

impl Goal {
    fn has_news(&self) -> bool {
        !self.sent_done && (self.done || self.progress > self.sent)
    }
}

fn hash(key: &str) -> String {
    let digest = Sha256::digest(key.as_bytes());
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// The parts of the device's own record that a first player starts from.
#[derive(Default, Deserialize)]
#[serde(default)]
struct DeviceRecord {
    achievements: BTreeMap<String, DeviceGoal>,
    scores: BTreeMap<String, Vec<DeviceScore>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct DeviceGoal {
    unlocked: bool,
    progress: u32,
}

#[derive(Deserialize)]
struct DeviceScore {
    score: i32,
}

impl Earned {
    /// The slot of `game`'s document: games that share a saves folder never share one.
    pub fn slot(game: &str) -> String {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
        let name = game.chars().map(|c| if plain(c) { c } else { '_' });
        format!("linterna-social-{}", name.collect::<String>())
    }

    /// `game`'s document in `slots`. The first time, it starts from the device's own record, so that what was earned
    /// before the game had a platform is sent too. A damaged one is set aside, which the text says, and starts empty,
    /// since the device's record does not say who earned what. An error means there is one that must not be replaced.
    pub fn load(
        slots: &mut dyn SaveStore,
        game: &str,
        tables: &[ScoreTable],
    ) -> Result<(Earned, Option<String>), String> {
        let slot = Earned::slot(game);
        let Some(text) = slots.read(&slot)? else {
            let record = slots.read(RECORD_SLOT).ok().flatten();
            let record = record.and_then(|text| serde_json::from_str(&text).ok());
            let earned = Earned::from_record(record.unwrap_or_default(), tables);
            return Ok((earned, None));
        };
        if sealed_hash(&text).is_some()
            && let Ok(mut earned) = serde_json::from_str::<Earned>(&text)
        {
            earned.ask_again();
            return Ok((earned, None));
        }
        let aside = format!("{slot}-unreadable");
        slots.write(&aside, &text)?;
        let problem = format!("the record is damaged and was set aside as {aside}");
        Ok((Earned::default(), Some(problem)))
    }

    fn from_record(record: DeviceRecord, tables: &[ScoreTable]) -> Earned {
        let mut unassigned = Tally::default();
        for (id, old) in record.achievements {
            let goal = Goal {
                progress: old.progress,
                done: old.unlocked,
                ..Goal::default()
            };
            unassigned.achievements.insert(id, goal);
        }
        for table in tables {
            if let Some(best) = record.scores.get(table.id).and_then(|s| s.first()) {
                unassigned.score(table.id, best.score, table.beats(0, 1));
            }
        }
        Earned {
            before: Some(unassigned.clone()),
            unassigned,
            ..Earned::default()
        }
    }

    /// Replaces `game`'s document in `slots` in one step.
    pub fn save(&self, slots: &mut dyn SaveStore, game: &str) -> Result<(), String> {
        let body = serde_json::to_string(self).map_err(|e| e.to_string())?;
        slots.write(&Earned::slot(game), &seal(&body))
    }

    /// The player the platform knows as `key` is signed in: what waited is theirs, and so is everything from here on.
    pub fn signed_in(&mut self, key: &str) {
        let player = hash(key);
        let at = self.players.iter().position(|t| t.player == player);
        let mut tally = at.map_or_else(Tally::default, |at| self.players.remove(at));
        tally.player = player;
        self.players.insert(0, tally);
        self.assign();
        let mut kept = 0..;
        self.players
            .retain(|tally| kept.next() < Some(PLAYERS) || tally.has_unsent());
    }

    /// Nobody is signed in: what waited, and everything from here on, is the last player's. If there never was one it
    /// goes on waiting.
    pub fn signed_out(&mut self) {
        self.assign();
    }

    /// Somebody is signed in whom the platform will not know again, so nothing can be kept for them, nor what was
    /// earned since the platform was asked.
    pub fn guest(&mut self) {
        self.unassigned = self.before.clone().unwrap_or_default();
        self.whose = Whose::Nobody;
    }

    /// Who is there has to be said again, so everything waits until it is. Asking once more before it is said changes
    /// nothing: what came since the first time may still be a guest's.
    pub fn ask_again(&mut self) {
        if self.whose != Whose::Unknown || self.before.is_none() {
            self.before = Some(self.unassigned.clone());
        }
        self.whose = Whose::Unknown;
    }

    fn assign(&mut self) {
        self.whose = Whose::First;
        if let Some(first) = self.players.first_mut() {
            first.take_in(std::mem::take(&mut self.unassigned));
            self.before = None;
        }
    }

    fn current(&mut self) -> Option<&mut Tally> {
        match self.whose {
            Whose::Nobody => None,
            Whose::First if !self.players.is_empty() => self.players.first_mut(),
            _ => Some(&mut self.unassigned),
        }
    }

    /// Takes in a report. True if it changed anything: one that names nothing the game lists does not.
    pub fn record(
        &mut self,
        report: Report,
        achievements: &[Achievement],
        tables: &[ScoreTable],
    ) -> bool {
        let Some(tally) = self.current() else {
            return false;
        };
        let (index, least, more) = match report {
            Report::Unlock { achievement } => (achievement, u32::MAX, 0),
            Report::Progress { achievement, value } => (achievement, value, 0),
            Report::AddProgress {
                achievement,
                amount,
            } => (achievement, 0, amount),
            Report::Score { table, score } => {
                let table = tables.get(table as usize);
                return table.is_some_and(|t| tally.score(t.id, score, t.beats(0, 1)));
            }
        };
        let Some(achievement) = achievements.get(index as usize) else {
            return false;
        };
        let unlock = matches!(report, Report::Unlock { .. });
        if achievement.target.is_none() && !unlock {
            return false;
        }
        let target = achievement.target.unwrap_or(1);
        let goal = tally.achievements.entry(achievement.id.into()).or_default();
        let old = *goal;
        goal.progress = old.progress.max(least).saturating_add(more).min(target);
        if goal.progress > old.progress {
            goal.added = old.added.saturating_add(more);
        }
        goal.done |= goal.progress >= target;
        *goal != old
    }

    /// Everything the first player's platform has not taken, of what the game still lists, achievements first. Nothing
    /// while it is not known who is there.
    pub fn unsent(&self, achievements: &[Achievement], tables: &[ScoreTable]) -> Vec<Unsent> {
        let known = self.whose == Whose::First;
        let Some(tally) = self.players.first().filter(|_| known) else {
            return Vec::new();
        };
        let goals = achievements.iter().filter_map(|achievement| {
            let goal = tally.achievements.get(achievement.id)?;
            let target = achievement.target.unwrap_or(1).max(1);
            let done = goal.done || goal.progress >= target;
            let progress = if done { target } else { goal.progress };
            goal.has_news().then(|| Unsent::Achievement {
                id: achievement.id.into(),
                progress,
                target,
                done,
            })
        });
        let scores = tables.iter().filter_map(|table| {
            Some(Unsent::Score {
                table: table.id.into(),
                score: tally.scores.get(table.id)?.0,
            })
        });
        goals.chain(scores).collect()
    }

    /// The platform has taken this for the player it knows as `key`. What they earned since stays.
    pub fn taken(&mut self, key: &str, sent: &Unsent) {
        let player = hash(key);
        let Some(tally) = self.players.iter_mut().find(|t| t.player == player) else {
            return;
        };
        match sent {
            Unsent::Achievement {
                id, progress, done, ..
            } => {
                if let Some(goal) = tally.achievements.get_mut(id) {
                    goal.sent = goal.sent.max(*progress);
                    goal.sent_done |= done;
                }
            }
            Unsent::Score { table, score } => {
                if tally.scores.get(table).is_some_and(|(s, _)| s == score) {
                    tally.scores.remove(table);
                }
            }
        }
    }
}
