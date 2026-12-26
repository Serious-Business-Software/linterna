//! The coordinator owns delivery order, viewport and map selection, and canonical input packing.

use fixed::{Fx, WorldPos};
use game::{Inputs, MouseInput, PlayerInput, Space};
use render::present::Camera;
use runtime::input::{
    ActionManifest, ActionMap, AimSource, AxisSource, BindingResolver, ContactId, ControlSnapshot,
    Controls, DigitalSource, GestureRecognizer, GestureSample, Gestures, HostEvent, LiveInput,
    LiveInputState, PadAxis, PadId, TextEvent, TouchPhase,
};

struct State {
    seen: Vec<[u32; 2]>,
    text: Vec<TextEvent>,
}

impl LiveInputState for State {
    fn ingest(&mut self, event: &HostEvent, viewport: [u32; 2]) {
        self.seen.push(viewport);
        if let HostEvent::Text(text) = event {
            self.text.push(text.clone());
        }
    }

    fn take_text(&mut self, out: &mut Vec<TextEvent>) {
        out.append(&mut self.text);
    }

    fn pad_for_player(&self, player: usize) -> Option<PadId> {
        (player == 0).then_some(7)
    }

    fn sample(
        &mut self,
        viewport: [u32; 2],
        _camera: &Camera,
        _space: Space,
        deadzone: f32,
    ) -> (Controls, Option<MouseInput>) {
        assert_eq!(self.seen, [[10, 20], [20, 40], [20, 40]]);
        assert_eq!(viewport, [20, 40]);
        assert_eq!(deadzone, 0.5);
        let mut players: [ControlSnapshot; 4] = Default::default();
        players[0].down.insert(DigitalSource::Tap);
        players[0].directions.insert(AxisSource::Pinch, 1);
        players[0].aim.insert(
            AimSource::Pad([PadAxis::RightX, PadAxis::RightY]),
            [10, -20],
        );
        (
            Controls::from_players(players),
            Some(MouseInput {
                pos: WorldPos {
                    chunk: [0, 0],
                    local: [Fx::from_int(1025), Fx::from_int(-1)],
                },
                ..MouseInput::default()
            }),
        )
    }
}

struct Resolver;

impl BindingResolver for Resolver {
    fn resolve(&self, _map: &ActionMap, controls: &Controls) -> [PlayerInput; 4] {
        assert!(controls.down(0, &DigitalSource::Tap));
        assert_eq!(controls.direction(0, &AxisSource::Pinch), 1);
        assert!(!controls.down(4, &DigitalSource::Tap));
        [PlayerInput {
            axis: [10, -20],
            buttons: 7,
        }; 4]
    }

    fn resolve_aim(&self, _map: &ActionMap, controls: &Controls) -> [Option<[i16; 2]>; 4] {
        std::array::from_fn(|player| {
            controls.aim(player, &AimSource::Pad([PadAxis::RightX, PadAxis::RightY]))
        })
    }
}

#[test]
fn coordinator_delivers_viewport_and_map_and_packs_canonical_input() {
    let camera = Camera::follow(WorldPos::default(), 1., 1.);
    let map = ActionMap::from_profile(&ActionManifest::default(), &Default::default()).unwrap();
    let _inert = LiveInput::new(map.clone(), [10, 20]);
    let state = State {
        seen: vec![],
        text: vec![],
    };
    let mut live = LiveInput::with_state(map, [10, 20], state);
    let map = ActionMap::from_profile(
        &ActionManifest {
            stick_deadzone: 0.5,
            ..ActionManifest::default()
        },
        &Default::default(),
    )
    .unwrap();
    live.set_map(map);
    let events = [
        HostEvent::Text(TextEvent::Preedit("é".into())),
        HostEvent::Viewport([20, 40]),
        HostEvent::Text(TextEvent::Commit("é".into())),
    ];
    live.ingest(&events);
    let mut text = vec![];
    live.take_text(&mut text);
    live.take_text(&mut text);
    assert_eq!(
        text,
        [
            TextEvent::Preedit("é".into()),
            TextEvent::Commit("é".into())
        ]
    );
    assert_eq!(live.pad_for_player(0), Some(7));
    let expected = Inputs {
        players: [PlayerInput {
            axis: [1, -1],
            buttons: 7,
        }; 4],
        aim: [Some([10, -20]), None, None, None],
        mouse: Some(MouseInput {
            pos: WorldPos::from_units(Fx::from_int(1025), Fx::from_int(-1)),
            ..MouseInput::default()
        }),
        ui: None,
        net: None,
        signal: None,
        motion: None,
        fingers: [None; 5],
        face: None,
        crank: None,
    };
    assert_eq!(live.sample(&Resolver, &camera, Space::World), expected);
}

struct Touch(bool);

impl GestureRecognizer for Touch {
    fn reset(&mut self, viewport: [u32; 2]) {
        assert_eq!(viewport, [1280, 720]);
        self.0 = false;
    }

    fn contact(&mut self, id: ContactId, phase: TouchPhase, px: [f32; 2]) {
        assert_eq!((id, phase, px), (7, TouchPhase::End, [8., 9.]));
        self.0 = true;
    }

    fn sample(&mut self) -> GestureSample {
        GestureSample {
            tap: std::mem::take(&mut self.0),
            ..GestureSample::default()
        }
    }
}

#[test]
fn gesture_interface_forwards_contacts_resets_and_samples() {
    let _inert = Gestures::new([1280, 720]);
    let mut touch = Gestures::with_recognizer([1280, 720], Touch(false));
    touch.contact(7, TouchPhase::End, [8., 9.]);
    assert!(touch.sample().tap);
    assert_eq!(touch.sample(), GestureSample::default());
    touch.contact(7, TouchPhase::End, [8., 9.]);
    touch.reset([1280, 720]);
    assert_eq!(touch.sample(), GestureSample::default());
}
