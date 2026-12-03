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
    fn sample(
        &mut self,
        viewport: [u32; 2],
        camera: &Camera,
        space: Space,
        deadzone: f32,
    ) -> (Controls, Option<MouseInput>);
}

struct InertState;

impl LiveInputState for InertState {
    fn ingest(&mut self, _event: &HostEvent, _viewport: [u32; 2]) {}
    fn take_text(&mut self, _out: &mut Vec<TextEvent>) {}
    fn pad_for_player(&self, _player: usize) -> Option<PadId> {
        None
    }
    fn sample(
        &mut self,
        _viewport: [u32; 2],
        _camera: &Camera,
        _space: Space,
        _deadzone: f32,
    ) -> (Controls, Option<MouseInput>) {
        (Controls::default(), None)
    }
}

/// Fixed coordinator for both runners. Owns event order, viewport, map, and packing.
pub struct LiveInput {
    map: ActionMap,
    viewport: [u32; 2],
    state: Box<dyn LiveInputState>,
}

impl LiveInput {
    /// The gate starts with inert state. The shared state lane supplies the live implementation.
    pub fn new(map: ActionMap, viewport: [u32; 2]) -> Self {
        Self::with_state(map, viewport, InertState)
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

    pub fn take_text(&mut self, out: &mut Vec<TextEvent>) {
        self.state.take_text(out);
    }

    pub fn pad_for_player(&self, player: usize) -> Option<PadId> {
        self.state.pad_for_player(player)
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
        }
        .clamped()
    }
}
