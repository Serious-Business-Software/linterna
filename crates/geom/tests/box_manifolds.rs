//! Two upright boxes find their contact from four gaps. The normal, the points, their order and the choice between equal
//! depths must be those of the general method for polygons, so its results are recorded here.

use fixed::{Fx, Vec2Fx};
use geom::Convex;
use geom::raw::contact_manifold;

struct Random(u64);

impl Random {
    /// A number from `low` to just below `high`.
    fn within(&mut self, low: i64, high: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (self.0 >> 20) as i64 % (high - low)
    }

    /// Half a width, from the smallest step to a wall, often a round number so that depths come out equal.
    fn half(&mut self) -> Fx {
        Fx(match self.within(0, 6) {
            0 => self.within(1, 9) as i32,
            1 => self.within(1, 200_000) as i32,
            2 => self.within(1, 1_000) as i32 * 65_536,
            _ => self.within(1, 5) as i32 * 32_768,
        })
    }

    /// A distance at which boxes with these halves overlap, touch, or just miss.
    fn apart(&mut self, a: Fx, b: Fx) -> Fx {
        let reach = i64::from(a.raw()) + i64::from(b.raw());
        let near = match self.within(0, 4) {
            0 => 0,
            1 => reach + self.within(-2, 3),
            2 => reach - self.within(0, 5) * 32_768,
            _ => self.within(-reach - 2, reach + 3),
        };
        Fx(if self.within(0, 2) == 0 { near } else { -near } as i32)
    }
}

fn add(hash: &mut u64, value: i64) {
    for byte in value.to_le_bytes() {
        *hash = (*hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01B3);
    }
}

/// Adds one contact to the hash. Returns its number of points.
fn see(hash: &mut u64, first: &Convex, second: &Convex) -> usize {
    let found = contact_manifold(first, second);
    let points = found.as_ref().map_or(&[][..], |found| &found.points);
    add(hash, points.len() as i64);
    if let Some(found) = &found {
        add(hash, i64::from(found.normal.x.raw()));
        add(hash, i64::from(found.normal.y.raw()));
    }
    for point in points {
        add(hash, i64::from(point.point.x.raw()));
        add(hash, i64::from(point.point.y.raw()));
        add(hash, i64::from(point.depth.raw()));
    }
    points.len()
}

#[test]
fn upright_boxes_touch_as_polygons_do() {
    let mut random = Random(0x6C62_272E_07BB_0142);
    let mut hash = 0xCBF2_9CE4_8422_2325;
    let mut counts = [0u32; 3];
    for _ in 0..60_000 {
        let a = Vec2Fx::new(random.half(), random.half());
        let b = Vec2Fx::new(random.half(), random.half());
        let by = Vec2Fx::new(random.apart(a.x, b.x), random.apart(a.y, b.y));
        let at = Vec2Fx::new(
            Fx(random.within(-9_000_000, 9_000_000) as i32),
            Fx(random.within(-9_000_000, 9_000_000) as i32),
        );
        let first = Convex::aabb(a).translate(at);
        let second = Convex::aabb(b).translate(at.add(by));
        counts[see(&mut hash, &first, &second)] += 1;
    }
    assert!(counts.iter().all(|&count| count > 1_000), "{counts:?}");
    // Not plain boxes: turned the other way round, started at another corner, with no width, rounded, too wide to
    // measure, and a box against a triangle.
    let corners = |points: &[(i32, i32)], radius: i32| {
        let core = points.iter().map(|&(x, y)| Vec2Fx::new(Fx(x), Fx(y)));
        Convex::from_parts_unchecked(core.collect(), Fx(radius))
    };
    let (u, far) = (65_536, 1_100_000_000);
    let plain = corners(&[(-u, -u), (u, -u), (u, u), (-u, u)], 0);
    for other in [
        corners(&[(u, -u), (u, u), (-u, u), (-u, -u)], 0),
        corners(&[(-u, -u), (-u, u), (u, u), (u, -u)], 0),
        corners(&[(0, -u), (0, -u), (0, u), (0, u)], 0),
        corners(&[(-u, -u), (u, -u), (u, u), (-u, u)], 7_000),
        corners(&[(-far, -u), (far, -u), (far, u), (-far, u)], 0),
        corners(&[(-u, -u), (u, -u), (0, u)], 0),
        corners(&[(-u, -u), (u, -u), (u + 9, u), (-u, u)], 0),
        corners(&[(-u, -u), (u / 2, -u), (u, u), (-u, u)], 0),
        corners(&[(-u, -u), (u, -u), (u, u), (-u / 2, u)], 0),
    ] {
        for (x, y) in [(0, 0), (u, 3), (2 * u, 0), (-u, u), (9, -2 * u)] {
            let moved = other.translate(Vec2Fx::new(Fx(x), Fx(y)));
            see(&mut hash, &plain, &moved);
            see(&mut hash, &moved, &plain);
        }
    }
    assert_eq!(
        hash, 0x5E51_C248_F077_74D9,
        "recorded with the method for polygons: {hash:#x}"
    );
}
