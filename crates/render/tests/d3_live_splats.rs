//! A live cloud of splats that asks for neither light nor bones is a plain one, to the last byte.

mod support {
    pub mod live_splats;
}
use assets3d::SplatExtras3d;
use render::capture::Capturer;
use support::live_splats::*;

#[test]
fn a_cloud_that_asks_for_nothing_is_a_plain_one() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(
        wall(20, 1.0, [200, 120, 40, 230]),
        &SplatExtras3d::default(),
    );
    let [plain, live] = [plain, |id, pos| live(id, pos, None)].map(|item| {
        let mut list = seen_from(at(0, 0, 0), perspective());
        list.push(1, sun(way(0, 0, -100), true));
        push(&mut list, 2, item(id, at(30, 0, -300)), &[], true);
        picture(&mut cap, &list)
    });
    assert!(plain.pixel(90, 80)[0] > 100, "{:?}", plain.pixel(90, 80));
    assert_eq!(plain.pixels, live.pixels);
}
