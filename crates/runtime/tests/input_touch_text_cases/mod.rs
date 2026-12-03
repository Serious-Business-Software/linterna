use crate::input_fixture::{Fixture, VIEWPORT};
use crate::input_touch_source::TouchDriver;
use game::Inputs;
use runtime::input::{
    Capture, DeviceEvent as D, HostEvent as H, InputBackend, KeyCode, TextEvent, TouchPhase as P,
};

pub trait TextDriver: InputBackend {
    fn enqueue(&mut self, events: Vec<H>);
    fn native_text(&mut self, ime: Option<&str>, platform: Option<&str>);
}

fn golden(name: &str) -> Vec<Inputs> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/input-contract")
        .join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

pub fn catch_up_cases(input: &mut Fixture, web: &mut impl TouchDriver) {
    web.contact(1, P::Start, [10., 10.]);
    web.contact(1, P::End, [10., 10.]);
    web.enqueue(vec![
        H::Device(D::Key(KeyCode::KeyD, true)),
        H::Device(D::Pointer([0., 0.])),
        H::Device(D::WheelLines(1.5)),
    ]);
    assert!(input.frame(web, 0).is_empty());
    assert!(input.frame(web, 0).is_empty());
    let mut actual = input.frame(web, 3);
    web.enqueue(vec![H::Device(D::WheelPixels(8.))]);
    actual.extend(input.frame(web, 1));
    assert_eq!(actual, golden("catch-up.json"));
}

pub fn touch_cases(input: &mut Fixture, web: &mut impl TouchDriver) {
    let viewport = [2560, 1600];
    let deliver = |input: &mut Fixture, web: &mut dyn TouchDriver| input.frame(web, 1)[0];
    web.enqueue(vec![H::Viewport(viewport)]);
    web.contact(0, P::Start, [10., 20.]); // Top letterbox bar.
    web.contact(0, P::End, [10., 60.]);
    assert_eq!(deliver(input, web), Inputs::default());

    // CSS coordinates project into a 1280x720 virtual screen inside the letterbox.
    web.contact(1, P::Start, [30., 90.]);
    web.contact(1, P::End, [38., 90.]);
    web.contact(2, P::Start, [50., 90.]);
    web.contact(2, P::End, [50., 90.]);
    web.pointer([15., 20.], true);
    assert_eq!(deliver(input, web), golden("tap.json")[0]);
    assert_eq!(deliver(input, web), Inputs::default());

    // A diagonal can exceed the radial threshold before either component does.
    web.contact(3, P::Start, [30., 90.]);
    web.contact(3, P::Move, [36., 84.]);
    assert_eq!(deliver(input, web), Inputs::default());
    web.contact(3, P::Move, [39., 81.]);
    assert_eq!(deliver(input, web).players[0].axis, [1, 1]);
    web.contact(3, P::Move, [31., 90.]);
    web.contact(3, P::End, [31., 90.]);
    assert_eq!(deliver(input, web), Inputs::default());

    web.contact(4, P::Start, [30., 90.]);
    web.contact(4, P::Move, [40., 90.]);
    web.contact(5, P::Start, [60., 90.]);
    web.contact(6, P::Start, [95., 90.]); // Extra contacts are ignored.
    web.contact(5, P::Move, [67., 90.]);
    assert_eq!(deliver(input, web), Inputs::default());
    web.contact(5, P::Move, [68., 90.]);
    assert_eq!(deliver(input, web).players[0].axis, [1, 0]);
    assert_eq!(deliver(input, web), Inputs::default());
    web.contact(5, P::Move, [60., 90.]);
    assert_eq!(deliver(input, web).players[0].axis, [-1, 0]);
    web.contact(5, P::End, [60., 90.]);
    web.contact(4, P::Move, [25., 90.]);
    web.contact(4, P::End, [25., 90.]);
    assert_eq!(deliver(input, web), Inputs::default());

    for (id, ticks, pressed) in [(7, 12, true), (8, 13, false)] {
        web.contact(id, P::Start, [30., 90.]);
        assert!(
            input
                .frame(web, ticks)
                .iter()
                .all(|frame| *frame == Inputs::default())
        );
        web.contact(id, P::End, [30., 90.]);
        assert_eq!(deliver(input, web).players[0].buttons != 0, pressed);
    }

    web.contact(9, P::Start, [30., 90.]);
    web.contact(9, P::End, [30., 90.]);
    web.contact(10, P::Cancel, [40., 90.]);
    assert_eq!(deliver(input, web), Inputs::default());
    web.contact(11, P::Start, [30., 90.]);
    web.enqueue(vec![H::Viewport(VIEWPORT)]);
    web.contact(11, P::End, [30., 90.]);
    assert_eq!(deliver(input, web), Inputs::default());

    web.contact(12, P::Start, [30., 90.]);
    web.contact(12, P::End, [30., 90.]);
    web.enqueue(vec![H::Device(D::Focus(false)), H::Device(D::Focus(true))]);
    assert_eq!(deliver(input, web), Inputs::default());
    web.pointer([0., 0.], false);
    assert!(deliver(input, web).mouse.is_some());
}

pub fn text_cases(input: &mut Fixture, native: &mut impl TextDriver) {
    native.enqueue(vec![
        H::Device(D::Key(KeyCode::KeyJ, true)),
        H::Device(D::Key(KeyCode::KeyD, true)),
        H::Text(TextEvent::Commit("discard outside capture".into())),
    ]);
    assert_eq!(input.frame(native, 1)[0].players[0].axis, [1, 0]);
    native.enqueue(vec![
        H::Capture(Capture::TextField),
        H::Device(D::Key(KeyCode::KeyD, true)),
        H::Device(D::Key(KeyCode::KeyJ, false)),
        H::Device(D::Key(KeyCode::KeyJ, true)),
        H::Text(TextEvent::Preedit("に".into())),
    ]);
    native.native_text(Some("日本é"), Some("日本é"));
    assert_eq!(input.frame(native, 1)[0], Inputs::default());
    let mut text = vec![];
    input.live.take_text(&mut text);
    input.live.take_text(&mut text);
    assert_eq!(
        text,
        [
            TextEvent::Preedit("に".into()),
            TextEvent::Commit("日本é".into()),
        ]
    );
    assert_eq!(input.tick(&[H::Capture(Capture::Play)]), Inputs::default());
    assert_eq!(
        input
            .tick(&[H::Device(D::Key(KeyCode::KeyJ, true))])
            .players[0]
            .buttons,
        1
    );
    let out = input.tick(&[
        H::Capture(Capture::Rebind),
        H::Device(D::Key(KeyCode::KeyD, true)),
        H::Capture(Capture::Play),
    ]);
    assert_eq!(out, Inputs::default());
}
