//! The suite every adapter must pass, run on the pretend platform and on ones that break one rule each.

use game::progress::{Achievement, ScoreTable};
use social::{Delivery, SocialAnswer, SocialBackend, SocialRequest, TestSocial, conformance};
use std::time::Duration;

static GOALS: [Achievement; 1] = [Achievement::new("first_win", "First win", "")];
static TABLES: [ScoreTable; 2] = [
    ScoreTable::new("points", "Points", 5),
    ScoreTable::new("laps", "Laps", 5).lower_is_better(),
];

#[derive(Clone, Copy, PartialEq)]
enum Habit {
    None,
    /// Gives whoever is signed in what another player earned.
    MixesPlayers,
    /// Says that it took what it does not know.
    TakesAnything,
    /// Never says what became of a send.
    Forgets,
}

struct Broken(TestSocial, Habit);

impl SocialBackend for Broken {
    fn id(&self) -> String {
        "broken".into()
    }

    fn begin(&mut self, mut request: SocialRequest) {
        if let SocialRequest::Send { player, .. } = &mut request
            && self.1 == Habit::MixesPlayers
        {
            *player = "test:Ann".into();
        }
        self.0.begin(request);
    }

    fn poll(&mut self) -> Option<SocialAnswer> {
        let mut answer = self.0.poll()?;
        if let SocialAnswer::Sent { delivery, .. } = &mut answer {
            if self.1 == Habit::Forgets {
                return None;
            }
            if self.1 == Habit::TakesAnything && matches!(delivery, Delivery::Refused(_)) {
                *delivery = Delivery::Taken;
            }
        }
        Some(answer)
    }
}

fn run(platform: &TestSocial, habit: Habit) -> Result<(), String> {
    let soon = Duration::from_millis(50);
    conformance::check("first_win", "points", 7, soon, || {
        Broken(platform.clone(), habit)
    })
}

#[test]
fn the_pretend_platform_passes_and_a_broken_one_does_not() {
    let platform = TestSocial::new(&GOALS, &TABLES);
    assert!(
        run(&platform, Habit::None)
            .unwrap_err()
            .contains("signed in")
    );
    platform.player_is(Some("Ann"));
    run(&platform, Habit::None).unwrap();
    assert_eq!(platform.achievement("Ann", "first_win"), Some((1, true)));
    assert_eq!(platform.score("Ann", "points"), Some(7));
    for (habit, why) in [
        (Habit::MixesPlayers, "another player"),
        (Habit::TakesAnything, "does not know"),
        (Habit::Forgets, "its ticket"),
    ] {
        let broken = run(&platform, habit).unwrap_err();
        assert!(broken.contains(why), "{broken}");
    }
}
