//! Places of a scene in its picture, and how bright they are. Places are in tenths of a unit, and pictures 160 by 120
//! pixels of a camera 60 degrees high.
#![allow(dead_code)]

use fixed::Fx;
use game::d3::{DrawItem3d, Light3dKind};

type V = [f64; 3];

/// The same thing, and when it is a lamp, as strong as this. A scene whose lamps are all out still has lights, and so does
/// not get the one of a scene without.
pub fn strong(item: &DrawItem3d, strength: i32) -> DrawItem3d {
    let mut item = item.clone();
    if let DrawItem3d::Light {
        kind, intensity, ..
    } = &mut item
        && !matches!(kind, Light3dKind::Directional { .. })
    {
        *intensity = Fx::from_int(strength);
    }
    item
}

fn sub(a: V, b: V) -> V {
    [0, 1, 2].map(|k| a[k] - b[k])
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: V) -> V {
    let long = dot(a, a).sqrt();
    a.map(|v| v / long)
}

/// A camera at a place that looks at another.
#[derive(Clone, Copy)]
pub struct Eye(pub [i32; 3], pub [i32; 3]);

impl Eye {
    /// The pixel that shows a place, across and down.
    pub fn pixel(&self, place: [i32; 3]) -> [usize; 2] {
        let real = |p: [i32; 3]| p.map(f64::from);
        let ahead = unit(sub(real(self.1), real(self.0)));
        let up = match self.0[0] == self.1[0] && self.0[2] == self.1[2] {
            true => [0.0, 0.0, -1.0],
            false => [0.0, 1.0, 0.0],
        };
        let right = unit(cross(ahead, up));
        let up = cross(right, ahead);
        let way = sub(real(place), real(self.0));
        let high = 60.0 / 30f64.to_radians().tan();
        let [x, y] = [right, up].map(|axis| dot(way, axis) / dot(way, ahead) * high);
        let at = [80.0 + x, 60.0 - y];
        assert!(
            (0.0..160.0).contains(&at[0]) && (0.0..120.0).contains(&at[1]),
            "{place:?} is at {at:?}"
        );
        at.map(|v| v as usize)
    }

    /// The green of the pixel that shows a place.
    pub fn green(&self, pixels: &[u8], place: [i32; 3]) -> i32 {
        let [x, y] = self.pixel(place);
        i32::from(pixels[(y * 160 + x) * 4 + 1])
    }
}

/// The most that any channel of two pictures differs by.
pub fn apart(a: &[u8], b: &[u8]) -> u8 {
    let pairs = a.iter().zip(b);
    pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap()
}
