//! Fixed-point distance falloff for positioned one-shots.

use game::Fx;
use serde::{Deserialize, Serialize};

/// Inner and outer radii in whole world units, with linear gain between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Falloff {
    pub inner: u32,
    pub outer: u32,
}

impl Falloff {
    pub(crate) fn gain(self, [dx, dy]: [i64; 2]) -> Option<Fx> {
        let units = u128::from(Fx::ONE.raw() as u32);
        let inner = u128::from(self.inner) * units;
        let outer = u128::from(self.outer) * units;
        let distance_sq =
            u128::from(dx.unsigned_abs()).pow(2) + u128::from(dy.unsigned_abs()).pow(2);
        if distance_sq >= outer * outer {
            return None;
        }
        if distance_sq <= inner * inner {
            return Some(Fx::ONE);
        }
        let distance = distance_sq.isqrt();
        let gain = (outer - distance) * units / (outer - inner);
        Some(Fx(gain as i32))
    }
}
