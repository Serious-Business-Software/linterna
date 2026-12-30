//! A gate in a stone arch: hold right to wind it up with two gears, and let go to let it down. Everything in the
//! picture is a [`Shape3`] of a few lines, made into a mesh once with [`Shape3::to_mesh`].

use linterna::d3::{Environment3d, Light3dKind, Sky3d, Tonemap3d};
use linterna::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// How many ticks it takes to wind the gate up.
pub const UP: u32 = 360;
/// How far the large gear turns in a tick. The small one has half as many teeth and turns twice as far.
const TURN: u32 = u32::MAX / 480;
const TEETH: u32 = 16;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GatehouseState {
    /// How far the gate is up, from 0 to [`UP`].
    pub wound: u32,
}

fn mm(n: i32) -> Fx {
    Fx::ratio(n, 1000)
}

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(mm(x), mm(y), mm(z))
}

fn about(axis: Vec3Fx, bits: u32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_bits(bits))
}

/// One part of a full turn that is cut into `parts`.
fn part(i: u32, parts: u32) -> u32 {
    (u64::from(i) * (1 << 32) / u64::from(parts)) as u32
}

/// A wall with an opening that is round on top, and a ring of stones around it.
pub fn arch() -> Shape3 {
    let sharp = Fx::ZERO;
    let on_its_side = QuatFx::from_axis_angle(Vec3Fx::X, Angle::QUARTER_TURN);
    let mut arch = Shape3::block(v(5000, 3000, 700), sharp).at(v(1000, 3000, 0));
    for i in 0..9 {
        let stone = Shape3::block(v(300, 400, 900), mm(60)).at(v(0, 1950, 0));
        let stone = stone.turned(about(Vec3Fx::Z, part(i, 16).wrapping_sub(1 << 30)));
        arch = arch.union(stone.at(v(0, 2000, 0)).made_of(1 + (i % 2) as u8), sharp);
    }
    let round = Shape3::cylinder(mm(1600), mm(2000)).turned(on_its_side);
    let door = Shape3::block(v(1600, 1500, 2000), sharp).at(v(0, 500, 0));
    arch.subtract(round.at(v(0, 2000, 0)), sharp)
        .subtract(door, sharp)
}

/// A gear that lies flat, with 1.26 metres around for each tooth.
pub fn gear(teeth: u32) -> Shape3 {
    let (sharp, pitch) = (Fx::ZERO, 200 * teeth as i32);
    let mut gear = Shape3::cylinder(mm(pitch - 380), mm(300));
    for i in 0..teeth {
        let tooth = Shape3::block(v(400, 300, 220), sharp).at(v(pitch - 40, 0, 0));
        gear = gear.union(tooth.turned(about(Vec3Fx::Y, part(i, teeth))), sharp);
    }
    for i in 0..5 {
        let hole = Shape3::cylinder(mm(pitch / 6), mm(400)).at(v(pitch / 2, 0, 0));
        gear = gear.subtract(hole.turned(about(Vec3Fx::Y, part(i, 5))), sharp);
    }
    let axle = Shape3::cylinder(mm(pitch / 5), mm(600)).made_of(1);
    gear.union(axle, sharp)
}

/// Bars that end in points.
pub fn gate() -> Shape3 {
    let bar = |half| Shape3::block(half, Fx::ZERO);
    let mut gate = bar(v(1700, 90, 60)).at(v(0, 900, 0));
    for y in [1800, 2700, 3500] {
        gate = gate.union(bar(v(1700, 90, 60)).at(v(0, y, 0)), Fx::ZERO);
    }
    for i in -3..=3 {
        let point = Shape3::cone(mm(200), mm(450)).turned(about(Vec3Fx::X, 1 << 31));
        let bar = bar(v(100, 1600, 100)).at(v(0, 2050, 0));
        let bar = bar.union(point.at(v(0, 500, 0)), Fx::ZERO);
        gate = gate.union(bar.at(v(i * 500, 0, 0)), Fx::ZERO);
    }
    gate
}

/// Hills all around, with a flat place in the middle.
fn land() -> Shape3 {
    let hills = Shape3::hills(5, Fx::from_int(9), Fx::from_int(22)).at(v(0, -2500, 0));
    let flat = Shape3::ball(Fx::from_int(40)).at(v(0, -40_000, 0));
    let above = Shape3::cylinder(Fx::from_int(11), Fx::from_int(20)).at(v(0, 20_000, 0));
    let block = Shape3::block(v(40_000, 14_000, 40_000), Fx::ZERO);
    let hills = hills.subtract(above, Fx::from_int(4));
    hills
        .union(flat, Fx::from_int(3))
        .intersect(block, Fx::ZERO)
}

struct Props {
    arch: GeneratedMesh3d,
    gears: [GeneratedMesh3d; 2],
    gate: GeneratedMesh3d,
    land: GeneratedMesh3d,
}

/// They are always the same, so they are made once and are no part of the state.
static PROPS: LazyLock<Props> = LazyLock::new(|| {
    let mesh = |shape: Shape3, cell, edges, colors: &[Color]| {
        let mesh = shape.to_mesh(cell, edges).expect("a shape with an end");
        let data = MeshData3d::from_shape(&mesh, &FieldLook3d::colors(colors));
        GeneratedMesh3d::new(data).expect("a small mesh")
    };
    let rgb = |r, g, b| Color::Rgba(Rgba::rgb(r, g, b));
    let stone = [rgb(150, 142, 130), rgb(178, 166, 146), rgb(128, 118, 108)];
    let metal = [rgb(214, 160, 70), rgb(120, 116, 120)];
    let (fine, sharp) = (CellSize3::Eighth, Edges3::Sharp);
    let gear = |teeth| mesh(gear(teeth), fine, sharp, &metal);
    Props {
        arch: mesh(arch(), fine, sharp, &stone),
        gears: [gear(TEETH), gear(TEETH / 2)],
        gate: mesh(gate(), fine, sharp, &[rgb(96, 88, 84)]),
        land: mesh(land(), CellSize3::One, Edges3::Round, &[rgb(116, 146, 82)]),
    }
});

pub struct Gatehouse;

impl Game for Gatehouse {
    type Config = ();
    type State = GatehouseState;
    const NAME: &'static str = "gatehouse";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _seed: u32) -> Result<GatehouseState, ConfigError> {
        Ok(GatehouseState::default())
    }

    fn tick(state: &mut GatehouseState, inputs: &Inputs, _ctx: &mut TickCtx) {
        state.wound = if inputs.players[0].axis[0] > 0 {
            (state.wound + 1).min(UP)
        } else {
            state.wound.saturating_sub(3)
        };
    }

    fn hash(state: &GatehouseState, h: &mut StateHasher) {
        h.write_u32(state.wound);
    }

    fn draw_3d(state: &GatehouseState, out: &mut DrawList3d) {
        let rgb = |r, g, b| Color::Rgba(Rgba::rgb(r, g, b));
        let place = |x, y, z| WorldPos3::ORIGIN.offset(v(x, y, z));
        out.set_camera(Camera3d::look_at(
            place(-3600, 3400, 10_500),
            place(900, 2700, 0),
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(46),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(200),
            },
        ));
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: rgb(84, 134, 196),
                horizon: rgb(222, 220, 206),
                nadir: rgb(96, 88, 80),
            },
            ambient_intensity: Fx::ratio(2, 5),
            tonemap: Tonemap3d::Aces,
            ..Environment3d::default()
        });
        let sun = DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: v(700, -1000, -800),
            },
            color: rgb(255, 240, 214),
            intensity: Fx::from_int(3),
            shadows: true,
        };
        out.push(1, sun);

        let mut push = |id, at, rot, scale, mesh: &GeneratedMesh3d, metallic, roughness| {
            let mut material = Material3d::pbr(Color::White);
            (material.metallic, material.roughness) = (metallic, roughness);
            let item = DrawItem3d::GeneratedMesh {
                pose: Pose3d { pos: at, rot },
                scale: Vec3Fx::splat(scale),
                mesh: mesh.clone(),
                material,
                textures: None,
                cast_shadows: true,
            };
            out.push(id, item);
        };
        let (still, one, half) = (QuatFx::IDENTITY, Fx::ONE, Fx::ratio(1, 2));
        push(2, place(0, 0, 0), still, one, &PROPS.land, 0, 240);
        push(3, place(0, 0, 0), still, one, &PROPS.arch, 0, 220);
        let up = place(0, state.wound as i32 * 3000 / UP as i32, 0);
        push(4, up, still, one, &PROPS.gate, 160, 120);
        // The gears are made at twice their size, so that their teeth are a few cells wide.
        let upright = QuatFx::from_axis_angle(Vec3Fx::X, Angle::QUARTER_TURN);
        let spin = |bits| about(Vec3Fx::Z, bits) * upright;
        let turn = state.wound.wrapping_mul(TURN);
        // A tooth of the small gear starts half a tooth further, so that it meets a gap.
        let small = part(1, TEETH).wrapping_sub(turn.wrapping_mul(2));
        let [large_gear, small_gear] = &PROPS.gears;
        push(
            5,
            place(3900, 2000, 900),
            spin(turn),
            half,
            large_gear,
            200,
            90,
        );
        push(
            6,
            place(3900, 4400, 900),
            spin(small),
            half,
            small_gear,
            200,
            90,
        );
    }
}
