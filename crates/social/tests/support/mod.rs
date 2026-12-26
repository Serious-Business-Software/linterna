//! A platform whose answers a test writes down, and a game's side of the service.
#![allow(dead_code)]

use game::social::Social;
use game::{Event, Inputs, Signal, TickCtx};
use services::Service;
use social::{Player, SocialAnswer, SocialBackend, SocialRequest, SocialService};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct Script {
    asked: Arc<Mutex<Vec<SocialRequest>>>,
    answers: Arc<Mutex<VecDeque<SocialAnswer>>>,
}

impl SocialBackend for Script {
    fn id(&self) -> String {
        "script".into()
    }

    fn begin(&mut self, request: SocialRequest) {
        self.asked.lock().unwrap().push(request);
    }

    fn poll(&mut self) -> Option<SocialAnswer> {
        self.answers.lock().unwrap().pop_front()
    }
}

impl Script {
    pub fn say(&self, answer: SocialAnswer) {
        self.answers.lock().unwrap().push_back(answer);
    }

    pub fn signs_in(&self, key: &str) {
        let name = format!("{key}'s name");
        let key = key.into();
        self.say(SocialAnswer::Player(Some(Player { key, name })));
    }

    /// What was asked since the last call.
    pub fn asked(&self) -> Vec<SocialRequest> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }
}

/// The service, the game's state and a clock.
pub struct Desk {
    pub script: Script,
    pub service: SocialService,
    pub game: Social,
    pub now_ms: u64,
    /// Every signal the game heard.
    pub heard: Vec<Signal>,
}

impl Desk {
    pub fn new(script: Script, service: SocialService) -> Desk {
        Desk {
            script,
            service,
            game: Social::default(),
            now_ms: 0,
            heard: Vec::new(),
        }
    }

    /// Runs `ticks` ticks, `ms` apart.
    pub fn run(&mut self, ticks: u32, ms: u64) {
        for _ in 0..ticks {
            self.tick(ms, |_, _| ());
        }
    }

    /// One tick `ms` later, on which the game does `act`.
    pub fn tick(&mut self, ms: u64, act: impl FnOnce(&mut Social, &mut TickCtx)) {
        self.now_ms += ms;
        let signal = self.service.poll(self.now_ms);
        self.heard.extend(signal);
        self.game.update(&Inputs {
            signal,
            ..Inputs::default()
        });
        let mut ctx = TickCtx::new(1, 0);
        act(&mut self.game, &mut ctx);
        let events: Vec<Event> = ctx.events().to_vec();
        for event in &events {
            if let Some(report) = game::progress::Report::from_event(event) {
                self.service.report(report, self.now_ms);
            } else {
                self.service.handle(event, self.now_ms);
            }
        }
    }

    /// Runs until the game has an answer, and returns it.
    pub fn result(&mut self) -> Option<game::social::SocialResult> {
        for _ in 0..20 {
            self.run(1, 16);
            if self.game.result().is_some() {
                return self.game.result();
            }
        }
        None
    }
}
