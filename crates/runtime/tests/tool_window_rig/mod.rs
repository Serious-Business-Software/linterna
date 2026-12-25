//! A window with tools but no window: its frames, its tools thread turned by hand once a frame, and an agent.
#![allow(dead_code)] // Each test file uses its own part of this.

use crate::tool_panel_rig::*;
use game::WidgetId;
use runtime::config::ConfigWatch;
use runtime::input::HostEvent;
use runtime::tool_window::mail::Mailman;
use runtime::tool_window::{ToolWindow, WindowFrame};
use std::time::Duration;
use tools::{Answer, Caller, Shelf, Tool};

pub struct Rig<const TUNES: bool> {
    pub live: Live<TUNES>,
    pub watch: ConfigWatch,
    pub window: ToolWindow<Bench<TUNES>>,
    pub man: Mailman,
    pub caller: Caller,
    pub frames: u64,
    /// How long everything takes: the clock moves by this each time it is read.
    pub slow: Duration,
    /// What the frames had to say, all together.
    pub notes: Vec<[String; 2]>,
    /// Last, so that the folder outlives what uses it.
    pub files: Files,
}

impl<const TUNES: bool> Rig<TUNES> {
    pub fn new() -> Rig<TUNES> {
        let files = Files::new();
        let (mail, man) = Mailman::new(&files.0, "bench");
        let mut rig = Rig {
            live: live(),
            watch: files.watch(),
            window: ToolWindow::new(&files.0, mail),
            man,
            caller: Caller::new(&files.0),
            frames: 0,
            slow: Duration::ZERO,
            notes: Vec::new(),
            files,
        };
        rig.frame(&[]);
        rig
    }

    pub fn shelf(&self) -> Shelf {
        Shelf::new(&self.files.0)
    }

    /// The agent's time, which goes with the frames.
    pub fn time(&self) -> Duration {
        Duration::from_secs(1000) + frame_time(self.frames)
    }

    pub fn frame(&mut self, events: &[HostEvent]) -> WindowFrame {
        self.frames += 1;
        let mut time = frame_time(self.frames);
        let clock = || {
            time += self.slow;
            time
        };
        let watch = Some(&mut self.watch);
        let frame = (self.window).frame(&mut self.live, watch, events, VIEWPORT, clock);
        self.notes.extend(frame.notes.clone());
        assert!(self.man.turn(self.time()));
        frame
    }

    /// Enough frames for a request to come, and for its answer to go.
    pub fn settle(&mut self) {
        (0..4).for_each(|_| _ = self.frame(&[]));
    }

    pub fn ask(&mut self, name: &str, tool: Option<&Tool>) {
        let time = self.time();
        self.caller.open(name, tool, None, time).unwrap();
        self.settle();
    }

    pub fn result(&self, name: &str) -> Answer {
        self.caller.result(name, None, self.time()).unwrap()
    }

    pub fn click(&mut self, id: WidgetId) -> WindowFrame {
        let events = click(self.window.panel().expect("no tool is open"), id);
        let frame = self.frame(&events);
        self.settle();
        frame
    }

    /// The open tool's title.
    pub fn title(&self) -> Option<&str> {
        Some(&self.window.panel()?.tool().title)
    }
}
