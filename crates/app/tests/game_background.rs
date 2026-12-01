use app::game_cmd::{Common, capture_image, session_at};
use game::{Color, Game};

#[test]
fn lantern_has_a_black_void_and_pong_keeps_the_default() {
    let lantern = session_at::<lantern::Lantern>(
        include_str!("../../lantern/lantern.json"),
        &Common::default(),
        0,
    )
    .unwrap();
    assert_eq!(
        lantern::Lantern::background(lantern.state()),
        Some(Color::Black)
    );
    let pong =
        session_at::<pong::Pong>(include_str!("../../pong/pong.json"), &Common::default(), 0)
            .unwrap();
    assert_eq!(pong::Pong::background(pong.state()), None);
    // A corner far from the lit area: black for Lantern, the usual slate for Pong.
    let dark = capture_image(&lantern, [320, 180]).unwrap().pixel(316, 176);
    assert!(dark[0] <= 12 && dark[1] <= 12 && dark[2] <= 14, "{dark:?}");
    let slate = capture_image(&pong, [320, 180]).unwrap().pixel(316, 90);
    assert!(slate[0] > 40 && slate[2] > slate[0], "{slate:?}");
}
