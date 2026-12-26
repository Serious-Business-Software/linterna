use std::collections::{HashMap, HashSet};

use game::{Inputs, MouseInput, PlayerInput, Space};
use render::present::Camera;

use super::{ActionMap, AimSource, AxisSource, DigitalSource, HostEvent, PadId, TextEvent};

/// Quantized sources for one slot, supplied by the sampler to build read-only controls.
#[derive(Default)]
pub struct ControlSnapshot {
    pub down: HashSet<DigitalSource>,
    pub directions: HashMap<AxisSource, i8>,
    pub aim: HashMap<AimSource, [i16; 2]>,
}

/// Read-only sample after capture, assignment, and source quantization.
#[derive(Default)]
pub struct Controls {
    players: [ControlSnapshot; 4],
}

impl Controls {
    pub fn from_players(players: [ControlSnapshot; 4]) -> Self {
        Self { players }
    }

    pub fn down(&self, player: usize, source: &DigitalSource) -> bool {
        self.players
            .get(player)
            .is_some_and(|slot| slot.down.contains(source))
    }

    pub fn direction(&self, player: usize, source: &AxisSource) -> i8 {
        self.players
            .get(player)
            .and_then(|slot| slot.directions.get(source))
            .copied()
            .unwrap_or(0)
    }

    pub fn aim(&self, player: usize, source: &AimSource) -> Option<[i16; 2]> {
        self.players.get(player)?.aim.get(source).copied()
    }
}

pub trait BindingResolver {
    /// Resolve one snapshot into the four recorded digital player slots.
    fn resolve(&self, map: &ActionMap, controls: &Controls) -> [PlayerInput; 4];

    /// Resolve optional aim separately so digital player slots retain their existing shape.
    fn resolve_aim(&self, _map: &ActionMap, _controls: &Controls) -> [Option<[i16; 2]>; 4] {
        [None; 4]
    }
}

/// State and projection seam used to run the coordinator with scripted input.
pub trait LiveInputState {
    fn ingest(&mut self, event: &HostEvent, viewport: [u32; 2]);
    fn take_text(&mut self, out: &mut Vec<TextEvent>);
    fn pad_for_player(&self, player: usize) -> Option<PadId>;
    /// Maps pointers and contacts through `setup`'s frame from now on (E5 rule 7); scripted states ignore it.
    fn set_screen(&mut self, _setup: game::ScreenSetup) {}
    /// Releases all currently held and tapped keyboard keys without changing capture mode or other devices.
    fn clear_keys(&mut self) {}
    /// Releases held and tapped keyboard keys, pointer buttons/wheel, gamepad buttons/axes, and
    /// touch gestures without altering capture mode, cursor position, or pad slot assignments.
    fn clear_controls(&mut self) {
        self.clear_keys();
    }
    fn set_pointer_mode(&mut self, _mode: Option<game::d3::PointerMode3d>, _locked: bool) {}
    fn sample(
        &mut self,
        viewport: [u32; 2],
        camera: &Camera,
        space: Space,
        deadzone: f32,
    ) -> (Controls, Option<MouseInput>);
}

/// Fixed coordinator for both runners. Owns event order, viewport, map, and packing.
pub struct LiveInput {
    map: ActionMap,
    viewport: [u32; 2],
    state: Box<dyn LiveInputState>,
}

impl LiveInput {
    /// The production coordinator: the shared live state with the contact gesture recognizer.
    pub fn new(map: ActionMap, viewport: [u32; 2]) -> Self {
        Self::with_state(map, viewport, super::LiveState::new(viewport))
    }

    pub fn with_state(
        map: ActionMap,
        viewport: [u32; 2],
        state: impl LiveInputState + 'static,
    ) -> Self {
        Self {
            map,
            viewport,
            state: Box::new(state),
        }
    }

    pub fn ingest(&mut self, events: &[HostEvent]) {
        for event in events {
            if let HostEvent::Viewport(viewport) = event {
                self.viewport = *viewport;
            }
            self.state.ingest(event, self.viewport);
        }
    }

    pub fn set_map(&mut self, map: ActionMap) {
        self.map = map;
    }

    /// Maps pointers and contacts through `setup`'s frame onto its screen from now on (E5 rule 7).
    pub fn set_screen(&mut self, setup: game::ScreenSetup) {
        self.state.set_screen(setup);
    }

    /// Releases all currently held and tapped keyboard keys without changing capture mode or other devices.
    pub fn clear_keys(&mut self) {
        self.state.clear_keys();
    }

    /// Releases held and tapped keyboard keys, pointer buttons/wheel, gamepad buttons/axes, and
    /// touch gestures without altering capture mode, cursor position, or pad slot assignments.
    pub fn clear_controls(&mut self) {
        self.state.clear_controls();
    }

    pub fn take_text(&mut self, out: &mut Vec<TextEvent>) {
        self.state.take_text(out);
    }

    pub fn pad_for_player(&self, player: usize) -> Option<PadId> {
        self.state.pad_for_player(player)
    }

    pub fn set_pointer_mode(&mut self, mode: Option<game::d3::PointerMode3d>, locked: bool) {
        self.state.set_pointer_mode(mode, locked);
    }

    pub fn sample(
        &mut self,
        resolver: &dyn BindingResolver,
        camera: &Camera,
        space: Space,
    ) -> Inputs {
        let (controls, mouse) =
            self.state
                .sample(self.viewport, camera, space, self.map.deadzone());
        Inputs {
            players: resolver.resolve(&self.map, &controls),
            mouse,
            aim: resolver.resolve_aim(&self.map, &controls),
            ui: None,
            net: None,
            signal: None,
            motion: None,
            fingers: [None; 5],
            face: None,
            crank: None,
        }
        .clamped()
    }
}
