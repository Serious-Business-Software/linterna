use fixed::{Fx, Vec2Fx, WorldPos};
use game::{Color, DrawItem, DrawList, View};
use render::capture::{Capturer, check_size, describe};

fn at(x: Fx, y: Fx) -> WorldPos {
    WorldPos {
        chunk: [0, 0],
        local: [x, y],
    }
}

#[test]
fn check_size_rejects_a_zero_side_without_a_gpu() {
    let err = check_size([0, 360], 16384, 256 << 20).unwrap_err();
    assert!(err.to_string().contains("0x360"), "{err}");
    assert!(check_size([640, 0], 16384, 256 << 20).is_err());
    assert!(check_size([640, 360], 16384, 256 << 20).is_ok());
}

#[test]
fn describe_gives_bounds_to_two_decimal_places() {
    let mut list = DrawList::default();
    let half = Vec2Fx {
        x: Fx(1 << 14),
        y: Fx(1 << 15),
    };
    let center = at(Fx(3 << 15), Fx::ZERO);
    list.push(
        7,
        false,
        DrawItem::Rect {
            center,
            half,
            color: Color::White,
        },
    );
    assert_eq!(
        describe(&list),
        "1 draw item; id 7: x 1.25..1.75, y -0.50..0.50"
    );
}

#[test]
fn describe_never_prints_a_negative_zero() {
    let mut list = DrawList::default();
    let center = at(Fx(-1), Fx::ZERO);
    list.push(
        1,
        false,
        DrawItem::Circle {
            center,
            radius: Fx::ZERO,
            color: Color::White,
        },
    );
    assert_eq!(
        describe(&list),
        "1 draw item; id 1: x 0.00..0.00, y 0.00..0.00"
    );
}

#[test]
fn one_capturer_renders_several_captures() {
    let mut list = DrawList::default();
    let half = Vec2Fx {
        x: Fx::ONE,
        y: Fx::ONE,
    };
    let center = at(Fx::ZERO, Fx::ZERO);
    list.push(
        1,
        false,
        DrawItem::Rect {
            center,
            half,
            color: Color::White,
        },
    );
    let view = View {
        center,
        half_height: Fx::from_int(4),
    };
    let mut capturer = Capturer::new().expect("gpu");
    let a = capturer.capture(&list, &view, [64, 36]).unwrap();
    let b = capturer.capture(&list, &view, [32, 18]).unwrap();
    assert_eq!((a.width, a.height), (64, 36));
    assert_eq!((b.width, b.height), (32, 18));
}
