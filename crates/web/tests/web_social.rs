//! A registered browser game sends to the platform its entry names, and keeps what was not sent in the page's
//! storage.

use fixed::Fx;
use game::progress::ScoreTable;
use game::session::Session;
use game::social::Social;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use social::{SocialAnswer, SocialBackend, SocialRequest};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use web::GameEntry;
use web::settings::Storage;

struct Race;

static TABLES: [ScoreTable; 1] = [ScoreTable::new("points", "Points", 5)];

impl Game for Race {
    type Config = ();
    type State = Social;
    const NAME: &'static str = "web-race";
    const TICK_RATE: u32 = 60;
    const SOCIAL: bool = true;

    fn init(_: &(), _: u32) -> Result<Social, ConfigError> {
        Ok(Social::default())
    }

    fn tick(state: &mut Social, inputs: &Inputs, ctx: &mut TickCtx) {
        if !state.ready() {
            ctx.submit_score(0, 50);
        }
        state.update(inputs);
    }

    fn hash(state: &Social, h: &mut StateHasher) {
        state.hash_into(h);
    }

    fn draw(_: &Social, _: &mut DrawList) {}

    fn view(_: &Social) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(9),
        }
    }

    fn score_tables() -> &'static [ScoreTable] {
        &TABLES
    }
}

#[derive(Clone, Default)]
struct Page(Arc<Mutex<BTreeMap<String, String>>>);

impl Storage for Page {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
}

/// Nobody is signed in.
#[derive(Default)]
struct Nobody(bool);

impl SocialBackend for Nobody {
    fn id(&self) -> String {
        "nobody".into()
    }

    fn begin(&mut self, request: SocialRequest) {
        self.0 |= request == SocialRequest::Start;
    }

    fn poll(&mut self) -> Option<SocialAnswer> {
        std::mem::take(&mut self.0).then_some(SocialAnswer::Player(None))
    }
}

#[test]
fn a_page_plays_with_the_platform_its_entry_names() {
    let entry = GameEntry::new::<Race>("web-race", "null").social(|| Box::new(Nobody::default()));
    let page = Page::default();
    let host = entry.own_services().host::<Race, _>(page.clone());
    let mut host = host.unwrap().unwrap();
    let mut session = Session::<Race>::new((), 1, 60).unwrap();
    for now_ms in 0..20 {
        session.step(&Inputs {
            signal: host.next(now_ms),
            ..Inputs::default()
        });
        host.events(session.events(), now_ms);
    }
    assert!(session.state().available() && !session.state().signed_in());
    let kept = page.0.lock().unwrap();
    let kept = kept.iter().find(|(key, _)| key.contains("linterna-social"));
    assert!(kept.unwrap().1.contains("points"));
}
