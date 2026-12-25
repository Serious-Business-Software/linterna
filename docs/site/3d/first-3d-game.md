---
title: "Your first 3D game"
weight: 10
description: "A complete 3D game in one file: the features to turn on, the state in fixed point, a camera, a sun with shadows, lit shapes, a HUD, a headless test and a picture without a window."
engine_version: "%%ENGINE_VERSION%%"
---

This page makes a small 3D game from nothing: a ball rolls over a floor and picks up glowing orbs. The code is complete, and every line of it is compiled against %%ENGINE_VERSION%%.

## Set it up

Make a game as usual (see [Your first game](../start/first-game.md)), then turn 3D on. It is off by default, so that 2D games stay small.

```sh
cargo xtask new orb_run --path ~/games/orb_run
```

In its `Cargo.toml`, add the features you want to the `linterna` line. Keep the rest of the line as it is:

```toml
linterna = { path = "<your engine checkout>/crates/linterna", default-features = false, features = ["d3"] }
```

| Feature | What it adds | Page |
|---|---|---|
| `d3` | The 3D renderer, `linterna::scene3d` and `linterna::assets3d` | [Draw in 3D](drawing.md) |
| `skel3d` | Skeletal animation, `linterna::skel3d`. Turns on `d3` too | [Models and animation](models-and-animation.md) |
| `physics3d` | Rigid bodies and characters, `linterna::physics3d` and `linterna::geom3d` | [Physics and characters](physics.md) |
| `nav3d` | Navigation meshes, `linterna::nav3d` | [Find a way in 3D](navigation.md) |

The types you draw with (`linterna::d3`) are there without any feature, so a game compiles without `d3` and draws nothing in 3D. If you see only your HUD, the feature is missing.

## The game

Replace `src/lib.rs` with this:

```rust
use linterna::d3::{Environment3d, Fog3d, Light3dKind, Sky3d};
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Config {
    pub orbs: u32,
}

impl Default for Config {
    fn default() -> Self {
        Self { orbs: 6 }
    }
}

/// Everything that affects play, in fixed point. Metres, with y up.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct State {
    #[serde(with = "linterna::game::serde_fx")]
    pub x: Fx,
    #[serde(with = "linterna::game::serde_fx")]
    pub z: Fx,
    /// Where the orbs lie, in whole metres.
    pub orbs: Vec<[i32; 2]>,
    pub score: u32,
    pub tick: u32,
}

pub struct OrbRun;

/// Half the width of the square floor.
const HALF: i32 = 9;

fn at(x: Fx, y: Fx, z: Fx) -> WorldPos3 {
    WorldPos3::from_units(x, y, z)
}

fn still(pos: WorldPos3) -> Pose3d {
    Pose3d { pos, rot: QuatFx::IDENTITY }
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgba(Rgba::rgb(r, g, b))
}

impl Game for OrbRun {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "orb_run";
    const TICK_RATE: u32 = 60;

    fn init(config: &Config, seed: u32) -> Result<State, ConfigError> {
        let mut rng = Rng::new(seed);
        let mut spot = || rng.range(-7, 7);
        let orbs = (0..config.orbs).map(|_| [spot(), spot()]).collect();
        Ok(State { x: Fx::ZERO, z: Fx::from_int(4), orbs, score: 0, tick: 0 })
    }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.tick += 1;
        let [right, up] = inputs.players[0].axis;
        let speed = Fx::ratio(1, 10);
        let edge = Fx::from_int(HALF - 1);
        state.x = (state.x + speed * Fx::from_int(right.into())).clamp(-edge, edge);
        // The camera looks along -z, so up on the stick is -z in the world.
        state.z = (state.z - speed * Fx::from_int(up.into())).clamp(-edge, edge);
        let (x, z) = (state.x, state.z);
        let before = state.orbs.len();
        state.orbs.retain(|&[ox, oz]| {
            (Fx::from_int(ox) - x).abs() + (Fx::from_int(oz) - z).abs() > Fx::ONE
        });
        for _ in state.orbs.len()..before {
            state.score += 1;
            ctx.emit_at_3d("pickup", 0, 1, at(x, Fx::ONE, z));
        }
    }

    fn hash(state: &State, h: &mut StateHasher) {
        h.write_fx(state.x);
        h.write_fx(state.z);
        for [x, z] in &state.orbs {
            h.write_i32(*x);
            h.write_i32(*z);
        }
        h.write_u32(state.score);
        h.write_u32(state.tick);
    }

    fn draw_3d(state: &State, out: &mut DrawList3d) {
        let player = at(state.x, Fx::ratio(1, 2), state.z);
        out.set_camera(Camera3d::look_at(
            player.offset(Vec3Fx::new(Fx::ZERO, Fx::from_int(7), Fx::from_int(9))),
            player,
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(50),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(120),
            },
        ));
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: rgb(44, 70, 130),
                horizon: rgb(240, 170, 120),
                nadir: rgb(90, 80, 100),
            },
            fog: Some(Fog3d {
                color: rgb(226, 160, 120),
                density: Fx::ratio(1, 90),
                start_dist: Fx::from_int(14),
                height_falloff: Fx::ratio(1, 20),
            }),
            ..Environment3d::default()
        });
        // One sun. It is the only light that casts shadows.
        out.push(1, DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 2)),
            },
            color: rgb(255, 226, 190),
            intensity: Fx::from_int(3),
            shadows: true,
        });
        // The floor: a box whose top is at y = 0.
        out.push(2, DrawItem3d::Primitive {
            pose: still(at(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO)),
            scale: Vec3Fx::new(Fx::from_int(HALF * 2), Fx::ONE, Fx::from_int(HALF * 2)),
            shape: Primitive3d::Box,
            material: Material3d::pbr(rgb(120, 140, 120)),
            cast_shadows: true,
        });
        out.push(3, DrawItem3d::Primitive {
            pose: still(player),
            scale: Vec3Fx::ONE,
            shape: Primitive3d::Sphere,
            material: Material3d { roughness: 60, ..Material3d::pbr(rgb(230, 90, 60)) },
            cast_shadows: true,
        });
        // Glowing orbs that turn. The id stays with the orb's place, so motion between ticks is smooth.
        let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(state.tick as i32 * 3 % 360));
        for &[x, z] in &state.orbs {
            let id = 100 + ((x + 8) * 16 + z + 8) as u32;
            out.push(id, DrawItem3d::Primitive {
                pose: Pose3d { pos: at(Fx::from_int(x), Fx::ratio(3, 4), Fx::from_int(z)), rot: turn },
                scale: Vec3Fx::splat(Fx::ratio(1, 2)),
                shape: Primitive3d::Box,
                material: Material3d {
                    emissive: Rgba::rgb(90, 230, 240),
                    emissive_strength: Fx::from_int(2),
                    ..Material3d::pbr(rgb(90, 230, 240))
                },
                cast_shadows: true,
            });
        }
    }

    // The 2D draw list goes over the 3D picture, for the HUD.
    fn draw(state: &State, out: &mut DrawList) {
        out.push_in(Space::Screen, 1, false, DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(24), Fx::from_int(20)),
            text: format!("ORBS {}", state.score),
            font: FontId::DEFAULT,
            px: 28,
            color: Color::White,
            align: Default::default(),
            max_width: None,
            layer: 1,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_orb_in_the_way_is_picked_up() {
        let mut s = Session::<OrbRun>::new(Config::default(), 7, 60).unwrap();
        s.with_state(|st| st.orbs = vec![[0, 0]]);
        let mut forward = Inputs::default();
        forward.players[0].axis = [0, 1];
        for _ in 0..60 {
            s.step(&forward);
        }
        assert_eq!(s.state().score, 1);
    }
}
```

Set `{"orbs": 6}` in `orb_run.json`, delete the starter's `tests/` folder or change it to suit, and play it with `cargo run`. WASD or a stick rolls the ball.

## What is different from 2D

- **`draw_3d` draws the world.** It gets a `DrawList3d`: set a camera, set the environment, then push items with an id. Nothing shows in 3D without a camera.
- **`draw` is the HUD.** The 2D draw list goes over the 3D picture. A 3D game has no 2D world, so leave `view` out and push with `Space::Screen`. Menus from `Game::ui` go on top as always.
- **State stays in fixed point.** `Fx`, `Vec3Fx`, `WorldPos3` and `QuatFx` hold 3D state, and no float goes into it. `Fx` has no serde of its own: put `#[serde(with = "linterna::game::serde_fx")]` on a field, and `serde_pos3`, `serde_vec3` and `serde_quat` from the same place for the 3D types.
- **Ids carry motion.** The renderer blends each item from its place in the last tick to its place in this one, by id. Give a thing the same id every tick, and never give its id to another thing in the next tick, or that thing flies across the screen.
- **+y is up, and the camera looks along -z.** One unit is a metre in the engine's own defaults (gravity is 9.81). Colours are ordinary sRGB.

## Take a picture of it

An example in `examples/shot.rs` draws the game with no window. It needs the `window` feature, which the starter has on by default, and a GPU:

```rust,fragment
use linterna::prelude::*;

fn main() -> anyhow::Result<()> {
    let mut session = Session::<orb_run::OrbRun>::new(orb_run::Config::default(), 7, 60)?;
    for _ in 0..20 {
        session.step(&Inputs::default());
    }
    linterna::screenshot::save_png(&session, [1280, 720], std::path::Path::new("shot.png"))?;
    Ok(())
}
```

```sh
cargo run --example shot
```

Look at the picture after every change to how the game looks. [Check a 3D game without looking](checking.md) has more ways to do that, and checks that need no picture.

## Larger examples

Two samples in the engine checkout are complete 3D games. They open a window:

```sh
cargo run -p samples --features d3 --bin arena_3d
cargo run -p samples --features d3 --bin tactics_25d
```

- `crates/samples/src/arena_3d.rs`: first-person look, a level from JSON, physics, an animated character with foot placement, a model in its hand, two players, and a bot that finds its way.
- `crates/samples/src/tactics_25d.rs`: 2.5D, with 2D sprites standing on a stepped 3D board, and a mouse that picks cells.

For a phone game, see [Portrait games and phones](../build/portrait-and-phones.md). `Camera3d` keeps its vertical field of view, so a portrait screen sees less to the sides: use a wider `fov_y` there.
