use linterna::d3::ColliderRole3d;
use linterna::game::Netplay;
use linterna::game::session::Session;
use linterna::prelude::*;
use netplay::{InputScript, sync_test};
use samples::arena_3d::{Arena3d, Arena3dConfig};

#[test]
fn arena3d_physics_passes_netplay_sync_test() {
    assert_eq!(Arena3d::NETPLAY, Netplay::players(2, 2));
    let cfg = serde_json::to_value(Arena3dConfig::default()).expect("config json");
    let script = InputScript::new(99);
    sync_test::<Arena3d>(cfg.clone(), 42, 240, 4, &script).expect("rollback netplay parity");

    if cfg!(feature = "d3") {
        let mut s_open = Session::<Arena3d>::from_json(cfg.clone(), 7, u32::MAX).expect("session");
        let mut spatial = linterna::d3::SpatialWorld3d::new();
        Arena3d::spatial_3d(s_open.state(), &mut spatial);
        assert!(
            spatial
                .bodies
                .iter()
                .any(|b| b.role == ColliderRole3d::Dynamic),
            "Arena3d spatial_3d must report dynamic physics colliders"
        );

        let mut walk_fwd = Inputs::default();
        walk_fwd.players[0].axis = [0, 1];
        for _ in 0..90 {
            s_open.step(&walk_fwd);
        }
        assert!(
            Fx(s_open.state().pos_q16[2]) < Fx::ratio(19, 2),
            "open door_blocker should allow player through doorway (z={})",
            Fx(s_open.state().pos_q16[2]).raw()
        );

        let mut s_closed = Session::<Arena3d>::from_json(cfg, 7, u32::MAX).expect("session");
        let mut close_door = Inputs::default();
        close_door.players[0].buttons = buttons::SECONDARY;
        s_closed.step(&close_door);
        for _ in 0..90 {
            s_closed.step(&walk_fwd);
        }
        assert!(
            Fx(s_closed.state().pos_q16[2]) > Fx::from_int(10),
            "closed door_blocker must physically stop player at doorway (z={})",
            Fx(s_closed.state().pos_q16[2]).raw()
        );

        let mut back = Inputs::default();
        back.players[0].axis = [0, -1];
        for _ in 0..10 {
            s_closed.step(&back);
        }
        let mut fire = Inputs::default();
        fire.players[0].buttons = buttons::ACTION;
        s_closed.step(&fire);
        assert!(!s_closed.state().bolts.is_empty());
        for _ in 0..10 {
            s_closed.step(&Inputs::default());
        }
        assert!(
            s_closed.state().bolts.is_empty(),
            "bolt fired at closed door_blocker must be stopped by physics raycast"
        );
    }
}
