//! Slimes that hop about: turn with the mouse or the arrows, and shoot. A slime that is hit splits in two, a small one
//! bursts, and halves that meet again melt back together. Each slime is a [`Blob3`]: a few balls on springs, with one
//! skin.

use linterna::d3::{Environment3d, Light3dKind, Sky3d, Tonemap3d};
use linterna::fixed::Ray3;
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

pub const EYE: Vec3Fx = Vec3Fx::new(Fx::ZERO, Fx::ratio(17, 5), Fx::from_int(8));
/// A slime with fewer balls than this bursts when it is hit.
pub const SMALL: usize = 4;
const LARGE: usize = 12;
/// The ticks before a hop in which a slime crouches.
const CROUCH: u32 = 16;

/// One ball of a slime.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ball {
    #[serde(with = "linterna::game::serde_vec3")]
    pub at: Vec3Fx,
    /// Metres a second.
    #[serde(with = "linterna::game::serde_vec3")]
    pub speed: Vec3Fx,
    #[serde(with = "linterna::game::serde_fx")]
    pub radius: Fx,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slime {
    pub id: u32,
    /// The first is the middle, and the others hang on it.
    pub balls: Vec<Ball>,
    /// Ticks to the next hop.
    pub wait: u32,
    /// Ticks since it split.
    pub age: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlimeState {
    pub slimes: Vec<Slime>,
    pub next_id: u32,
    pub yaw: u32,
    pub pitch: i32,
    pub look: LookTracker,
    /// Ticks to the next shot.
    pub reload: u32,
    #[serde(with = "linterna::game::serde_vec3")]
    pub shot: Vec3Fx,
    pub burst: u32,
}

fn mm(n: i32) -> Fx {
    Fx::ratio(n, 1000)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(mm(x), mm(y), mm(z))
}

/// Where ball `i` of a slime hangs, from the middle.
fn place(i: usize, crouch: bool) -> Vec3Fx {
    let around = Angle::from_bits((i as u32).wrapping_mul(0x61c8_8647));
    let (out, up) = match (i < 8, crouch) {
        (true, false) => (620, -180),
        (true, true) => (800, -300),
        (false, false) => (300, 480),
        (false, true) => (420, 150),
    };
    QuatFx::from_axis_angle(Vec3Fx::Y, around).rotate(v(out, up, 0))
}

impl Slime {
    pub fn middle(&self) -> Vec3Fx {
        self.balls[0].at
    }

    /// The skin, from the middle.
    pub fn blob(&self) -> Blob3 {
        let mut blob = Blob3::new(mm(450));
        for ball in &self.balls {
            let at = ball.at.sub_sat(self.middle());
            // A slime never has more balls than a blob has room for.
            let _ = blob.ball(at, ball.radius, 0);
        }
        blob
    }

    fn step(&mut self, target: Vec3Fx, random: u32) {
        let tick = |per_second: i32| Fx::ratio(per_second, 60);
        let on_ground = self.balls[0].at.y < mm(800);
        self.age += 1;
        self.wait = self
            .wait
            .saturating_sub(u32::from(on_ground || self.wait > 0));
        if self.wait == 0 && on_ground {
            let way = target.sub_sat(self.middle());
            let way = Vec3Fx::new(way.x, Fx::ZERO, way.z).normalize_or_zero();
            for (i, ball) in self.balls.iter_mut().enumerate() {
                let up = if i == 0 { 7000 } else { 6000 };
                ball.speed = way.scale_sat(mm(2600)).add_sat(v(0, up, 0));
            }
            self.wait = 80 + random % 60;
        }
        let crouch = self.wait < CROUCH;
        let (middle, mut pull) = (self.balls[0], Vec3Fx::ZERO);
        for (i, ball) in self.balls.iter_mut().enumerate() {
            if i > 0 {
                let off = middle.at.add_sat(place(i, crouch)).sub_sat(ball.at);
                let drag = middle.speed.sub_sat(ball.speed).scale_sat(tick(7));
                let spring = off.scale_sat(tick(90)).add_sat(drag);
                ball.speed = ball.speed.add_sat(spring);
                pull = pull.sub_sat(spring);
            }
            let goal = if i == 0 { mm(560) } else { mm(380) };
            ball.radius = ball
                .radius
                .add_sat(goal.sub_sat(ball.radius).mul_sat(mm(60)));
        }
        let share = Fx::ratio(1, 2 * self.balls.len() as i32);
        self.balls[0].speed = middle.speed.add_sat(pull.scale_sat(share));
        for ball in &mut self.balls {
            ball.speed.y = ball.speed.y.sub_sat(tick(18));
            ball.at = ball.at.add_sat(ball.speed.scale_sat(tick(1)));
            let ground = ball.radius.mul_sat(mm(850));
            if ball.at.y < ground {
                let slow = mm(800);
                ball.at.y = ground;
                ball.speed = Vec3Fx::new(
                    ball.speed.x.mul_sat(slow),
                    ball.speed.y.max(Fx::ZERO),
                    ball.speed.z.mul_sat(slow),
                );
            }
        }
    }
}

impl SlimeState {
    pub fn turn(&self) -> QuatFx {
        let (yaw, pitch) = (self.yaw, self.pitch as u32);
        QuatFx::from_yaw_pitch_roll(Angle::from_bits(yaw), Angle::from_bits(pitch), Angle::ZERO)
    }

    fn drop_new(&mut self) {
        let ball = |i| Ball {
            at: v(0, 6000, 0).add_sat(if i == 0 {
                Vec3Fx::ZERO
            } else {
                place(i, false)
            }),
            speed: Vec3Fx::ZERO,
            radius: mm(380),
        };
        self.slimes.push(Slime {
            id: self.next_id,
            balls: (0..10).map(ball).collect(),
            wait: 90,
            age: 0,
        });
        self.next_id += 1;
    }

    /// Cuts a slime along the way of the shot, so that one half goes left and the other right.
    fn split(&mut self, index: usize, way: Vec3Fx) {
        let mut old = self.slimes.remove(index);
        if old.balls.len() < SMALL {
            self.burst += 1;
            return;
        }
        let side = way.cross(Vec3Fx::Y).normalize_or_zero();
        old.balls.sort_by_key(|ball| ball.at.dot(side));
        let right = old.balls.split_off(old.balls.len() / 2);
        for (balls, to) in [(old.balls, -3), (right, 3)] {
            let kick = side.scale_sat(Fx::from_int(to)).add_sat(v(0, 4000, 0));
            let push = |ball: Ball| Ball {
                speed: ball.speed.add_sat(kick),
                ..ball
            };
            self.slimes.push(Slime {
                id: self.next_id,
                balls: balls.into_iter().map(push).collect(),
                wait: 60 + self.next_id * 7 % 40,
                age: 0,
            });
            self.next_id += 1;
        }
    }

    fn shoot(&mut self) {
        let way = self.turn().rotate(Vec3Fx::NEG_Z);
        let hits = self.slimes.iter().enumerate().filter_map(|(i, slime)| {
            // A blob is asked from its own middle.
            let from = EYE.sub_sat(slime.middle());
            let hit = slime
                .blob()
                .raycast(Ray3::new(from, way, Fx::from_int(40))?)?;
            Some((hit.toi, i))
        });
        let hit = hits.min();
        let far = hit.map_or(Fx::from_int(40), |(toi, _)| toi);
        self.shot = EYE.add_sat(way.scale_sat(far));
        self.reload = 18;
        if let Some((_, index)) = hit {
            self.split(index, way);
        }
    }

    /// Halves that touch some time after they split are one again.
    fn melt(&mut self) {
        for a in 0..self.slimes.len() {
            for b in a + 1..self.slimes.len() {
                let (one, two) = (&self.slimes[a], &self.slimes[b]);
                let near = one.middle().sub_sat(two.middle()).length() < mm(1500);
                let few = one.balls.len() + two.balls.len() <= LARGE;
                if near && few && one.age.min(two.age) > 150 {
                    let two = self.slimes.remove(b);
                    self.slimes[a].balls.extend(two.balls);
                    return;
                }
            }
        }
    }
}

pub struct Slimes;

impl Game for Slimes {
    type Config = ();
    type State = SlimeState;
    const NAME: &'static str = "slime";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _seed: u32) -> Result<SlimeState, ConfigError> {
        let mut state = SlimeState {
            slimes: Vec::new(),
            next_id: 100,
            yaw: 0,
            pitch: Angle::from_degrees(-18).bits() as i32,
            look: LookTracker::default(),
            reload: 0,
            shot: Vec3Fx::ZERO,
            burst: 0,
        };
        state.drop_new();
        Ok(state)
    }

    fn tick(state: &mut SlimeState, inputs: &Inputs, ctx: &mut TickCtx) {
        let [yaw, pitch] = state.look.step(inputs, 0, Angle::from_degrees(90), 60);
        let steep = i64::from(Angle::from_degrees(60).bits());
        let [right, up] = inputs.players[0].axis.map(|a| i64::from(a) << 23);
        state.yaw = (i64::from(state.yaw) + yaw - right) as u32;
        state.pitch = (i64::from(state.pitch) + pitch + up).clamp(-steep, steep) as i32;
        state.reload = state.reload.saturating_sub(1);
        if inputs.players[0].buttons & buttons::ACTION != 0 && state.reload == 0 {
            state.shoot();
        }
        let middles: Vec<_> = state.slimes.iter().map(|s| (s.id, s.middle())).collect();
        for slime in &mut state.slimes {
            // To the nearest other slime, or anywhere on the floor.
            let away = |at: Vec3Fx| at.sub_sat(slime.middle()).length();
            let others = middles.iter().filter(|(id, _)| *id != slime.id);
            let friend = others.map(|(_, at)| *at).min_by_key(|at| away(*at));
            let random = ctx.rand(1, slime.id);
            let [x, z] = [random, random >> 16].map(|r| (r % 6000) as i32 - 3000);
            let target = friend.filter(|_| slime.age > 100).unwrap_or(v(x, 0, z));
            slime.step(target, random >> 8);
        }
        state.melt();
        if state.slimes.is_empty() {
            state.drop_new();
        }
    }

    fn hash(state: &SlimeState, h: &mut StateHasher) {
        let write = |h: &mut StateHasher, v: Vec3Fx| [v.x, v.y, v.z].map(|v| h.write_fx(v));
        for slime in &state.slimes {
            for n in [slime.id, slime.wait, slime.age, slime.balls.len() as u32] {
                h.write_u32(n);
            }
            for ball in &slime.balls {
                write(h, ball.at);
                write(h, ball.speed);
                h.write_fx(ball.radius);
            }
        }
        for n in [state.next_id, state.yaw, state.reload, state.burst] {
            h.write_u32(n);
        }
        h.write_i32(state.pitch);
        state.look.hash_into(h);
        write(h, state.shot);
    }

    fn pointer_3d(_: &SlimeState) -> Option<PointerMode3d> {
        Some(PointerMode3d::LockedLook)
    }

    fn draw_3d(state: &SlimeState, out: &mut DrawList3d) {
        let rgb = |r, g, b| Color::Rgba(Rgba::rgb(r, g, b));
        let still = |at: Vec3Fx| Pose3d {
            pos: WorldPos3::ORIGIN.offset(at),
            rot: QuatFx::IDENTITY,
        };
        out.set_camera(Camera3d {
            eye: still(EYE).pos,
            orientation: state.turn(),
            projection: Projection3d::Perspective {
                fov_y: Angle::from_degrees(50),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(120),
            },
            viewport: Viewport::FULL,
        });
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: rgb(70, 110, 170),
                horizon: rgb(226, 206, 190),
                nadir: rgb(110, 90, 84),
            },
            ambient_intensity: Fx::ratio(2, 5),
            tonemap: Tonemap3d::Aces,
            ..Environment3d::default()
        });
        let sun = DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: v(-600, -1000, -500),
            },
            color: rgb(255, 240, 214),
            intensity: Fx::from_int(3),
            shadows: true,
        };
        out.push(1, sun);
        let solid = |at, size, shape, color| DrawItem3d::Primitive {
            pose: still(at),
            scale: Vec3Fx::splat(mm(size)),
            shape,
            material: Material3d::pbr(color),
            cast_shadows: true,
        };
        let floor = [rgb(150, 116, 92), rgb(170, 134, 104)];
        for i in 0..36 {
            let at = v((i % 6) * 4000 - 10_000, -2000, (i / 6) * 4000 - 14_000);
            let color = floor[((i + i / 6) % 2) as usize];
            out.push(10 + i as u32, solid(at, 4000, Primitive3d::Box, color));
        }
        for slime in &state.slimes {
            let (id, middle, blob) = (slime.id * 8, slime.middle(), slime.blob());
            // The eyes lie on the skin, on the side of the player.
            let to_eye = EYE.sub_sat(middle).normalize_or_zero();
            let aside = to_eye.cross(Vec3Fx::Y).normalize_or_zero();
            for side in 0..2 {
                let across = aside.scale_sat(mm(side * 400 - 200)).add_sat(v(0, 180, 0));
                let from = to_eye.scale_sat(Fx::from_int(3)).add_sat(across);
                let ray = Ray3::new(from, to_eye.neg(), Fx::from_int(3));
                if let Some(hit) = ray.and_then(|ray| blob.raycast(ray)) {
                    let (at, id) = (middle.add_sat(hit.point), id + 2 * side as u32);
                    let white = solid(at, 260, Primitive3d::Sphere, rgb(250, 250, 244));
                    out.push(id + 1, white);
                    let at = at.add_sat(to_eye.scale_sat(mm(85)));
                    let black = solid(at, 130, Primitive3d::Sphere, rgb(24, 26, 30));
                    out.push(id + 2, black);
                }
            }
            let green = [rgb(96, 214, 92), rgb(60, 196, 150), rgb(150, 214, 70)];
            let jelly = DrawItem3d::Blob {
                pose: still(middle),
                blob,
                colors: vec![green[slime.id as usize % 3]],
                material: Material3d {
                    roughness: 50,
                    ..Material3d::pbr(Color::White)
                },
                cells: 32,
                cast_shadows: true,
            };
            out.push(id, jelly);
        }
        if state.reload > 12 {
            let spark = solid(state.shot, 240, Primitive3d::Sphere, rgb(255, 220, 90));
            out.push(2, spark);
        }
    }

    fn draw(_: &SlimeState, out: &mut DrawList) {
        let dot = DrawItem::Circle {
            center: WorldPos::from_units(Fx::from_int(640), Fx::from_int(360)),
            radius: Fx::from_int(5),
            color: Color::White,
        };
        out.push_in(Space::Screen, 1, false, dot);
    }
}
