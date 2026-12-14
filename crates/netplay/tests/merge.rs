//! Rollback netcode conformance tests 5 and 6, plus rule 11 local slot mapping.

use fixed::{Fx, WorldPos};
use game::session::{Session, prepare_inputs};
use game::widget::{Anchor, Place, Rejection};
use game::{
    ConfigError, DrawList, Game, Inputs, MouseInput, NetInputs, PlayerInput, StateHasher, TickCtx,
    UiAction, UiTree, View, WidgetId, buttons,
};
use netplay::{SlotInput, local_slots, merge, predict};
use serde::Serialize;

#[derive(Clone, Default, Serialize)]
struct TreeState {}

const ROOT: WidgetId = WidgetId::of("merge.root", 0);
const OFF: WidgetId = WidgetId::of("merge.off", 0);
const ON_A: WidgetId = WidgetId::of("merge.on_a", 0);
const ON_B: WidgetId = WidgetId::of("merge.on_b", 0);

struct TreeGame;

impl Game for TreeGame {
    type Config = ();
    type State = TreeState;
    const NAME: &'static str = "merge-tree";
    const TICK_RATE: u32 = 60;
    fn init(_config: &(), _seed: u32) -> Result<TreeState, ConfigError> {
        Ok(TreeState {})
    }
    fn tick(_state: &mut TreeState, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &TreeState, _h: &mut StateHasher) {}
    fn draw(_state: &TreeState, _out: &mut DrawList) {}
    fn view(_state: &TreeState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn ui(_state: &TreeState, ui: &mut UiTree) {
        ui.screen(ROOT, Place::screen(Anchor::Center), |n| {
            n.button(OFF, "Off").enabled(false);
            n.button(ON_A, "On A");
            n.button(ON_B, "On B");
        });
    }
}

fn mouse(x: i32, y: i32, btns: u8, wheel: i16) -> MouseInput {
    MouseInput {
        pos: WorldPos::from_units(Fx::from_int(x), Fx::from_int(y)),
        buttons: btns,
        wheel,
    }
}

#[test]
fn merge_follows_rule_9() {
    let p0 = mouse(10, 20, 1, 2);
    let p1 = mouse(30, 40, 2, -1);
    let p2 = mouse(50, 60, 4, 3);
    let p3 = mouse(70, 80, 1, 0);

    let slots = [
        SlotInput {
            player: PlayerInput {
                axis: [5, -1],
                buttons: buttons::ACTION | buttons::BACKGROUNDED | buttons::RESUMED,
            },
            aim: Some([-32768, 100]),
            pointer: Some(p0),
            ui: Some(UiAction::Activate(OFF)),
        },
        SlotInput {
            player: PlayerInput {
                axis: [0, 1],
                buttons: buttons::START | buttons::BACKGROUNDED,
            },
            aim: Some([0, 0]),
            pointer: Some(p1),
            ui: Some(UiAction::Activate(ON_A)),
        },
        SlotInput {
            player: PlayerInput {
                axis: [-1, 0],
                buttons: buttons::SECONDARY | buttons::RESUMED,
            },
            aim: Some([120, -240]),
            pointer: Some(p2),
            ui: Some(UiAction::Activate(ON_B)),
        },
        SlotInput {
            player: PlayerInput {
                axis: [1, 1],
                buttons: buttons::INTERACT,
            },
            aim: None,
            pointer: Some(p3),
            ui: Some(UiAction::Back),
        },
    ];

    // Present mask 0b0101 (slots 0 and 2 present; slots 1 and 3 absent).
    let (merged, candidates) = merge(&slots, 0b1111_0101);
    assert_eq!(
        merged.players,
        [
            PlayerInput {
                axis: [1, -1],
                buttons: buttons::ACTION,
            },
            PlayerInput::default(),
            PlayerInput {
                axis: [-1, 0],
                buttons: buttons::SECONDARY,
            },
            PlayerInput::default(),
        ]
    );
    assert_eq!(
        merged.aim,
        [Some([-32767, 100]), None, Some([120, -240]), None]
    );
    assert_eq!(merged.mouse, Some(p0));
    assert_eq!(merged.ui, None);
    assert_eq!(
        merged.net,
        Some(NetInputs {
            present: 0b0101,
            ui_player: 0,
            pointers: [Some(p0), None, Some(p2), None],
        })
    );
    assert_eq!(
        candidates,
        vec![(0, UiAction::Activate(OFF)), (2, UiAction::Activate(ON_B))]
    );

    // When slot 0 is absent, mouse is None even if other slots have pointers.
    let (no_slot0, cand_no0) = merge(&slots, 0b0010);
    assert_eq!(no_slot0.mouse, None);
    assert_eq!(no_slot0.pointer(0), None);
    assert_eq!(no_slot0.pointer(1), Some(p1));
    assert_eq!(no_slot0.aim[1], None, "zero aim canonicalizes to None");
    assert_eq!(no_slot0.players[1].buttons, buttons::START);
    assert_eq!(cand_no0, vec![(1, UiAction::Activate(ON_A))]);

    // When no slots are present, everything is idle and there are no candidates.
    let (empty, empty_cand) = merge(&slots, 0);
    assert_eq!(empty.players, [PlayerInput::default(); 4]);
    assert_eq!(empty.mouse, None);
    assert_eq!(empty.ui, None);
    assert_eq!(empty.net, Some(NetInputs::default()));
    assert!(empty_cand.is_empty());

    // Passing merge's candidates through prepare_inputs on a test tree picks the first passing candidate.
    let state = TreeState {};
    let (prepared, rejection) = prepare_inputs::<TreeGame>(&state, &merged, &candidates);
    assert_eq!(prepared.ui, Some(UiAction::Activate(ON_B)));
    assert_eq!(prepared.ui_player(), 2);
    assert_eq!(rejection, Some(Rejection::Disabled));

    // When all four slots are present, slot 0 is disabled so slot 1 passes ahead of slot 2 and slot 3.
    let (all_merged, all_candidates) = merge(&slots, 0b1111);
    assert_eq!(
        all_candidates,
        vec![
            (0, UiAction::Activate(OFF)),
            (1, UiAction::Activate(ON_A)),
            (2, UiAction::Activate(ON_B)),
            (3, UiAction::Back),
        ]
    );
    let (all_prepared, all_rej) = prepare_inputs::<TreeGame>(&state, &all_merged, &all_candidates);
    assert_eq!(all_prepared.ui, Some(UiAction::Activate(ON_A)));
    assert_eq!(all_prepared.ui_player(), 1);
    assert_eq!(all_rej, Some(Rejection::Disabled));

    // Unbased pointer in a present slot is rebased by merge, and Session::step clears ui_player on rejection.
    let unbased = MouseInput {
        pos: WorldPos {
            chunk: [0, 0],
            local: [Fx::from_int(1025), Fx::from_int(-1)],
        },
        buttons: 1,
        wheel: 0,
    };
    let mut unbased_slots = slots;
    unbased_slots[0].pointer = Some(unbased);
    let (rebased_merged, _) = merge(&unbased_slots, 0b0001);
    assert_eq!(rebased_merged.mouse, Some(unbased.clamped()));
    assert_eq!(rebased_merged.pointer(0), Some(unbased.clamped()));

    let mut session = Session::<TreeGame>::new((), 1, 4).unwrap();
    let rejected_online = Inputs {
        ui: Some(UiAction::Activate(OFF)),
        net: Some(NetInputs {
            present: 0b0101,
            ui_player: 2,
            pointers: [None; 4],
        }),
        ..Inputs::default()
    };
    session.step(&rejected_online);
    assert_eq!(session.ui_rejection(), Some(Rejection::Disabled));
    assert_eq!(session.record().inputs[0].ui, None);
    assert_eq!(session.record().inputs[0].ui_player(), 0);
}

#[test]
fn prediction_repeats_and_never_repeats_ui() {
    // A slot never heard predicts idle.
    assert_eq!(predict(&SlotInput::default()), SlotInput::default());

    let ptr = MouseInput {
        pos: WorldPos {
            chunk: [0, 0],
            local: [Fx::from_int(1025), Fx::from_int(-1)],
        },
        buttons: 3,
        wheel: 7,
    };
    let last = SlotInput {
        player: PlayerInput {
            axis: [-7, 9],
            buttons: buttons::ACTION | buttons::RUN | buttons::BACKGROUNDED | buttons::RESUMED,
        },
        aim: Some([-32768, -2000]),
        pointer: Some(ptr),
        ui: Some(UiAction::Activate(ON_A)),
    };
    let predicted = predict(&last);
    assert_eq!(
        predicted,
        SlotInput {
            player: PlayerInput {
                axis: [-1, 1],
                buttons: buttons::ACTION | buttons::RUN,
            },
            aim: Some([-32767, -2000]),
            pointer: Some(MouseInput {
                pos: ptr.clamped().pos,
                buttons: 3,
                wheel: 0,
            }),
            ui: None,
        }
    );

    // Zero aim canonicalizes to None under predict, and no pointer stays None.
    let no_ptr = SlotInput {
        player: PlayerInput {
            axis: [1, 0],
            buttons: buttons::START,
        },
        aim: Some([0, 0]),
        pointer: None,
        ui: Some(UiAction::Back),
    };
    assert_eq!(
        predict(&no_ptr),
        SlotInput {
            player: no_ptr.player,
            aim: None,
            pointer: None,
            ui: None,
        }
    );
}

#[test]
fn local_slots_maps_peer_owning_slots_1_and_2() {
    let ptr = MouseInput {
        pos: WorldPos {
            chunk: [0, 0],
            local: [Fx::from_int(1025), Fx::from_int(-1)],
        },
        buttons: 1,
        wheel: 4,
    };
    let mut raw = Inputs {
        mouse: Some(ptr),
        ui: Some(UiAction::Activate(ON_A)),
        ..Inputs::default()
    };
    raw.players[0] = PlayerInput {
        axis: [9, -9],
        buttons: buttons::ACTION | buttons::BACKGROUNDED,
    };
    raw.players[1] = PlayerInput {
        axis: [0, 1],
        buttons: buttons::SECONDARY | buttons::RESUMED,
    };
    raw.players[2] = PlayerInput {
        axis: [1, 1],
        buttons: buttons::START,
    };
    raw.aim[0] = Some([-32768, 50]);
    raw.aim[1] = Some([200, -300]);
    raw.aim[2] = Some([400, 400]);

    // Peer owns slots {1, 2} (mask 0b0110), with upper bits masked off.
    let mapped = local_slots(&raw, 0b1111_0110);
    assert_eq!(mapped[0], None);
    assert_eq!(mapped[3], None);
    assert_eq!(
        mapped[1],
        Some(SlotInput {
            player: PlayerInput {
                axis: [1, -1],
                buttons: buttons::ACTION,
            },
            aim: Some([-32767, 50]),
            pointer: Some(ptr.clamped()),
            ui: Some(UiAction::Activate(ON_A)),
        })
    );
    assert_eq!(
        mapped[2],
        Some(SlotInput {
            player: PlayerInput {
                axis: [0, 1],
                buttons: buttons::SECONDARY,
            },
            aim: Some([200, -300]),
            pointer: None,
            ui: None,
        })
    );

    // Spectator owning no slots produces no slot inputs.
    assert_eq!(local_slots(&raw, 0), [None; 4]);
}
