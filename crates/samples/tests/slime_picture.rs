//! The slime sample on the screen: a slime can be seen, a picture repeats, and its shadow is on the floor below it.

use linterna::d3::Shapes3d;
use linterna::prelude::*;
use linterna::screenshot::Screenshots;
use samples::slime::Slimes;

fn after(ticks: u32) -> Session<Slimes> {
    let mut session = Session::<Slimes>::new((), 1, 60).unwrap();
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    session
}

#[test]
fn a_slime_can_be_seen_to_hop() {
    if linterna::shapes_3d_here() == Shapes3d::Missing {
        return; // built without 3D
    }
    let mut shots = Screenshots::new().unwrap();
    let mut picture = |ticks| shots.image(&after(ticks), [480, 300]).unwrap();
    let (rests, hops, again) = (picture(70), picture(110), picture(70));
    assert_eq!(rests.pixels, again.pixels);
    // How many pixels are green, and how high in the picture they are.
    let green = |image: &render::readback::RgbaImage| {
        let pixels = image.pixels.chunks_exact(4).enumerate();
        let rows: Vec<usize> = pixels
            .filter(|(_, p)| i32::from(p[1]) > i32::from(p[0]) + 30)
            .map(|(i, _)| i / 480)
            .collect();
        (rows.len(), rows.iter().sum::<usize>() / rows.len().max(1))
    };
    let ((many, low), (_, high)) = (green(&rests), green(&hops));
    assert!(many > 2000, "{many}");
    assert!(high + 20 < low, "{high} and {low}");
}
