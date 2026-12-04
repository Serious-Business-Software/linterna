//! A fixed-step camera for games that draw through a [`View`].

use fixed::{CHUNK_MASK, CHUNK_SHIFT, Ease, Fx, Tween, Vec2Fx, WorldPos, rand};

use crate::{SCREEN_SIZE, View};

const DEFAULT_VIEWPORT: [u32; 2] = [SCREEN_SIZE[0] as u32, SCREEN_SIZE[1] as u32];

/// Smooth follow, eased zoom, and deterministic screen shake.
#[derive(Clone, Debug)]
pub struct Camera {
    center: [i64; 2],
    target: Option<[i64; 2]>,
    deadzone: Vec2Fx,
    follow_rate: Fx,
    bounds: Option<Bounds>,
    viewport: [u32; 2],
    zoom: Tween,
    last_tick: u64,
    shake_seed: u32,
    shake_amplitude: Fx,
    trauma_decay: Fx,
    trauma: Fx,
    shake_offset: [i64; 2],
}

impl Camera {
    /// Starts at tick zero with a zero deadzone and a follow rate of one quarter per tick.
    pub fn new(center: WorldPos, half_height: Fx) -> Self {
        let half_height = half_height.max(Fx(1));
        Self {
            center: raw_position(center),
            target: None,
            deadzone: Vec2Fx::ZERO,
            follow_rate: Fx(Fx::ONE.raw() / 4),
            bounds: None,
            viewport: DEFAULT_VIEWPORT,
            zoom: Tween {
                from: half_height,
                to: half_height,
                start_tick: 0,
                duration_ticks: 0,
                ease: Ease::Linear,
            },
            last_tick: 0,
            shake_seed: 0,
            shake_amplitude: Fx::ONE,
            trauma_decay: Fx(Fx::ONE.raw() / 16),
            trauma: Fx::ZERO,
            shake_offset: [0; 2],
        }
    }

    /// Sets the deadzone half extents in world units and the fraction of the excess
    /// distance to move each tick. The rate is clamped to `0..=1`.
    pub fn set_follow(&mut self, deadzone: Vec2Fx, rate: Fx) {
        self.deadzone = Vec2Fx::new(deadzone.x.max(Fx::ZERO), deadzone.y.max(Fx::ZERO));
        self.follow_rate = rate.clamp(Fx::ZERO, Fx::ONE);
    }

    /// Sets the position to follow on subsequent ticks.
    pub fn follow(&mut self, target: WorldPos) {
        self.target = Some(raw_position(target));
    }

    /// Sets two opposite corners of the world rectangle. The camera fits the
    /// whole viewport within it, reducing the requested half height if necessary.
    pub fn set_bounds(&mut self, corners: Option<[WorldPos; 2]>) {
        self.bounds = corners.map(|corners| {
            let [a, b] = corners.map(raw_position);
            Bounds {
                min: std::array::from_fn(|i| a[i].min(b[i])),
                max: std::array::from_fn(|i| a[i].max(b[i])),
            }
        });
    }

    /// Supplies the width and height in pixels of the viewport used to draw
    /// this camera. The default (also used for a zero side) has a 16:9 aspect.
    pub fn set_viewport(&mut self, size: [u32; 2]) {
        self.viewport = if size.contains(&0) {
            DEFAULT_VIEWPORT
        } else {
            size
        };
    }

    /// The viewport in pixels used to draw this camera, as last set (or the default).
    pub fn viewport(&self) -> [u32; 2] {
        self.viewport
    }

    /// Sets the shake seed, maximum offset in world units per axis, and
    /// positive trauma decay per tick. Decay is clamped to one raw unit through one.
    pub fn set_shake(&mut self, seed: u32, amplitude: Fx, decay: Fx) {
        self.shake_seed = seed;
        self.shake_amplitude = amplitude.max(Fx::ZERO);
        self.trauma_decay = decay.clamp(Fx(1), Fx::ONE);
    }

    /// Adds shake trauma in `0..=1`, saturating accumulated trauma at one.
    pub fn add_trauma(&mut self, amount: Fx) {
        self.trauma = self
            .trauma
            .add(amount.clamp(Fx::ZERO, Fx::ONE))
            .min(Fx::ONE);
    }

    /// Starts easing the requested half height from the most recent tick
    /// (initially zero). A zero-duration zoom takes effect immediately.
    pub fn set_zoom(&mut self, half_height: Fx, duration_ticks: u32, ease: Ease) {
        self.zoom = Tween {
            from: self.requested_height(),
            to: half_height.max(Fx(1)),
            start_tick: self.last_tick,
            duration_ticks,
            ease,
        };
    }

    /// Call once per simulation tick. Follow advances once, the zoom samples
    /// the given tick, and trauma is sampled for shake before it decays.
    pub fn tick(&mut self, tick: u64) {
        self.last_tick = tick;
        if let Some(target) = self.target {
            let half = [self.deadzone.x, self.deadzone.y];
            for (i, (target, half)) in target.into_iter().zip(half).enumerate() {
                let delta = target - self.center[i];
                let half = i64::from(half.raw());
                let excess = delta - delta.clamp(-half, half);
                self.center[i] += follow_step(excess, self.follow_rate);
            }
        }
        if let Some((_, limits)) = self.framing() {
            self.center = limits.clamp(self.center);
        }

        let amplitude = self.trauma.mul(self.trauma).mul(self.shake_amplitude);
        self.shake_offset = std::array::from_fn(|axis| {
            let bits = rand(
                self.shake_seed,
                tick as u32,
                (tick >> 32) as u32,
                axis as u32,
            );
            let unit = Fx::ONE.raw();
            let noise = Fx((bits & (2 * unit as u32 - 1)) as i32 - unit);
            i64::from(noise.mul(amplitude).raw())
        });
        self.trauma = self.trauma.sub(self.trauma_decay).max(Fx::ZERO);
    }

    /// Presents the last tick's camera, clamping again after shake so the
    /// visible area stays within the world bounds.
    pub fn view(&self) -> View {
        let center = std::array::from_fn(|i| self.center[i] + self.shake_offset[i]);
        let (half_height, center) = match self.framing() {
            Some((height, limits)) => (height, limits.clamp(center)),
            None => (self.requested_height(), center),
        };
        View {
            center: world_position(center),
            half_height,
        }
    }

    fn requested_height(&self) -> Fx {
        self.zoom.value_at(self.last_tick).max(Fx(1))
    }

    fn framing(&self) -> Option<(Fx, Bounds)> {
        self.bounds
            .map(|bounds| bounds.fit(self.requested_height(), self.viewport))
    }
}

fn follow_step(excess: i64, rate: Fx) -> i64 {
    if rate == Fx::ZERO {
        return 0;
    }
    let magnitude = (i128::from(excess.abs()) * i128::from(rate.raw())) >> 16;
    // Move the last raw unit even when the fractional step rounds to zero.
    excess.signum() * (magnitude as i64).max(1)
}

fn raw_position(pos: WorldPos) -> [i64; 2] {
    let pos = pos.rebase();
    std::array::from_fn(|i| {
        (i64::from(pos.chunk[i]) << CHUNK_SHIFT) + i64::from(pos.local[i].raw())
    })
}

fn world_position(raw: [i64; 2]) -> WorldPos {
    let min = i64::from(i32::MIN) << CHUNK_SHIFT;
    let max = (i64::from(i32::MAX) << CHUNK_SHIFT) + i64::from(CHUNK_MASK);
    let raw = raw.map(|value| value.clamp(min, max));
    WorldPos {
        chunk: raw.map(|value| (value >> CHUNK_SHIFT) as i32),
        local: raw.map(|value| Fx((value & i64::from(CHUNK_MASK)) as i32)),
    }
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    min: [i64; 2],
    max: [i64; 2],
}

impl Bounds {
    fn clamp(self, center: [i64; 2]) -> [i64; 2] {
        std::array::from_fn(|i| center[i].clamp(self.min[i], self.max[i]))
    }

    fn fit(self, height: Fx, viewport: [u32; 2]) -> (Fx, Self) {
        let ratios = viewport_ratios(viewport);
        let mut height = height.raw() as u128;
        for (i, [numerator, denominator]) in ratios.into_iter().enumerate() {
            let room = ((self.max[i] - self.min[i]) / 2) as u128;
            height = height.min(room * denominator / numerator);
        }
        let inset = ratios.map(|[num, den]| (height * num).div_ceil(den) as i64);
        let limits = Self {
            min: std::array::from_fn(|i| self.min[i] + inset[i]),
            max: std::array::from_fn(|i| self.max[i] - inset[i]),
        };
        (Fx(height as i32), limits)
    }
}

/// The renderer keeps the virtual screen visible at every aspect ratio.
/// These fractions scale the nominal half height to the actual x/y extents.
fn viewport_ratios(viewport: [u32; 2]) -> [[u128; 2]; 2] {
    let [w, h] = viewport.map(u128::from);
    let [screen_w, screen_h] = DEFAULT_VIEWPORT.map(u128::from);
    if w * screen_h >= h * screen_w {
        [[w, h], [1, 1]]
    } else {
        [[screen_w, screen_h], [screen_w * h, screen_h * w]]
    }
}
