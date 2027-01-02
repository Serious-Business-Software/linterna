//! The stadium, the two teams that run in it, and the cameras.

use crate::body::{corner, fx, model, vec3};
use anyhow::Result;
use assets3d::{L3dSimBundle, ModelAsset3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d, Mesh3dId, ModelPack,
    Pose3d, Primitive3d, Projection3d, Sky3d,
};
use game::{Color, Rgba};
use skel3d::{Skeleton3d, SkeletonData3d};

pub const PLAYERS: usize = 22;
pub const VIEWS: [&str; 3] = ["behind the play", "sideline", "close-up"];

fn at([x, y, z]: [f32; 3]) -> WorldPos3 {
    WorldPos3::from_units(fx(x), fx(y), fx(z))
}

/// One side of the stands: two decks of steps, in squares half a unit long. Its near edge is 30 units from the middle.
pub fn stands() -> ModelAsset3d {
    let (rows, long) = (60u32, 300u32);
    let (mut vertices, mut indices) = (Vec::new(), Vec::new());
    for row in 0..rows {
        let deck = row / 35;
        let (out, up) = (
            30.0 + row as f32 * 0.8 - deck as f32 * 6.0,
            1.5 + row as f32 * 0.45 + deck as f32 * 5.0,
        );
        // A riser and a tread, each with corners of its own.
        for (from, to, normal) in [
            ([out, up - 0.45], [out, up], [-1.0, 0.0, 0.0]),
            ([out, up], [out + 0.8, up], [0.0, 1.0, 0.0]),
        ] {
            let first = vertices.len() as u32;
            for i in 0..=long {
                let z = i as f32 * 0.5 - long as f32 * 0.25;
                let shade = if normal[1] > 0.5 {
                    [92, 98, 110]
                } else {
                    [50, 60, 90]
                };
                vertices.extend([from, to].map(|[x, y]| corner([x, y, z], normal, shade)));
            }
            for i in 0..long {
                let a = first + 2 * i;
                indices.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]);
            }
        }
    }
    model((vertices, indices), Vec::new())
}

pub fn id(bytes: &'static [u8]) -> Mesh3dId {
    let blobs = Vec::leak(vec![bytes]);
    let pack = Box::leak(Box::new(ModelPack { blobs }));
    Mesh3dId { pack, index: 0 }
}

pub struct Player {
    mesh: Mesh3dId,
    rig: SkeletonData3d,
    clip: Option<u16>,
}

impl Player {
    pub fn new(bytes: &'static [u8]) -> Result<Player> {
        let rig = SkeletonData3d::from_sim(&L3dSimBundle::decode(bytes)?)?;
        let runs = |c: &&skel3d::ClipData3d| c.name.to_lowercase().contains("run");
        let clip = rig.clips().iter().find(runs).map(|c| c.name.clone());
        let clip = clip.and_then(|name| rig.clip_id(&name)).map(|c| c.0);
        Ok(Player {
            mesh: id(bytes),
            rig,
            clip,
        })
    }

    /// The pose in one tick of a run, from its own clip or by swinging the limbs.
    fn run(&self, tick: u32) -> Skeleton3d {
        let mut body = Skeleton3d::new();
        if let Some(clip) = self.clip.map(skel3d::Clip3dId) {
            body.anim.play(0, clip, true);
            (0..tick % 60).for_each(|_| body.step(&self.rig, 60, &mut Vec::new()));
            return body;
        }
        let swing = (tick as f32 * 0.21).sin();
        let mut pose = self.rig.setup_pose_eval();
        for (name, degrees) in [
            ("thigh_l", 45.0 * swing),
            ("thigh_r", -45.0 * swing),
            ("shin_l", -45.0 + 35.0 * swing),
            ("shin_r", -45.0 - 35.0 * swing),
            ("upper_l", -40.0 * swing),
            ("upper_r", 40.0 * swing),
            ("lower_l", 70.0),
            ("lower_r", 70.0),
        ] {
            if let Some(bone) = self.rig.bone_id(name) {
                let turn = QuatFx::from_axis_angle(Vec3Fx::X, Angle::from_degrees(degrees as i32));
                let rot = &mut pose.local[usize::from(bone.0)].rot;
                *rot = rot.mul(turn);
            }
        }
        body.set_pose_override(Some(pose));
        body
    }
}

/// Two teams of eleven that run through each other's lines.
fn place(i: usize) -> [f32; 3] {
    let (team, n) = (i / 11, i % 11);
    let away = if team == 0 { 1.0 } else { -1.0 };
    let (x, z) = match n {
        0..=4 => (n as f32 * 1.4 - 2.8, 1.0),
        5 | 6 => ((n as f32 - 5.5) * 34.0, 2.0),
        7 | 8 => ((n as f32 - 7.5) * 18.0, 4.0),
        _ => ((n as f32 - 9.5) * 5.0, 7.0),
    };
    [x * away, 0.0, z * away]
}

/// The eye, what it looks at, and the height of the picture in degrees. The first is the lens of the football game.
fn look(view: usize, frame: usize) -> ([f32; 3], [f32; 3], i32) {
    let drift = frame as f32 * 0.005;
    match view {
        0 => ([drift, 5.2, 16.0], [0.0, 0.5, -2.0], 48),
        1 => ([-34.0, 11.0, 2.0 + drift], [0.0, 1.0, 0.0], 32),
        _ => ([1.2 + drift, 1.7, 4.6], [0.2, 1.2, 0.0], 36),
    }
}

pub fn scene(player: &Player, stands: Mesh3dId, view: usize, frame: usize) -> DrawList3d {
    let mut list = DrawList3d::new();
    let (eye, to, lens) = look(view, frame);
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(lens),
        near: fx(0.15),
        far: fx(170.0),
    };
    list.set_camera(Camera3d::look_at(at(eye), at(to), Vec3Fx::Y, projection));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::new(190, 205, 225, 255))),
        ambient_intensity: Fx::ratio(41, 100),
        ..Environment3d::default()
    });
    let light = |kind, intensity, shadows| DrawItem3d::Light {
        kind,
        color: Color::White,
        intensity: fx(intensity),
        shadows,
    };
    let direction = vec3([0.49, -1.0, 0.41]);
    list.push(1, light(Light3dKind::Directional { direction }, 2.8, true));
    for i in 0..6 {
        let x = [-46.0, 46.0][i % 2];
        let pos = at([x, 27.5, (i / 2) as f32 * 50.0 - 50.0]);
        let kind = Light3dKind::Point {
            pos,
            range: fx(94.0),
        };
        list.push(2 + i as u32, light(kind, [1050.0, 2250.0][i % 2], false));
    }
    let mut slab = |id, pos, size, [r, g, b]: [u8; 3]| {
        let item = DrawItem3d::Primitive {
            pose: Pose3d {
                pos: at(pos),
                rot: QuatFx::IDENTITY,
            },
            scale: vec3(size),
            shape: Primitive3d::Box,
            material: Material3d::pbr(Color::Rgba(Rgba::new(r, g, b, 255))),
            cast_shadows: false,
        };
        list.push(id, item);
    };
    slab(10, [0.0, -0.1, 0.0], [160.0, 0.2, 200.0], [52, 104, 46]);
    for i in 0..21 {
        let z = i as f32 * 5.0 - 50.0;
        slab(20 + i, [0.0, 0.0, z], [48.8, 0.02, 0.12], [235, 238, 240]);
    }
    for (i, (degrees, out)) in [(0, 0.0), (180, 0.0), (90, 28.0), (270, 28.0)]
        .into_iter()
        .enumerate()
    {
        let rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(degrees));
        let item = DrawItem3d::Mesh {
            pose: Pose3d {
                pos: WorldPos3::ORIGIN.offset(rot.rotate(vec3([out, 0.0, 0.0]))),
                rot,
            },
            scale: Vec3Fx::ONE,
            mesh: stands,
            submesh: None,
            material_override: None,
            cast_shadows: false,
        };
        list.push(50 + i as u32, item);
    }
    for i in 0..PLAYERS {
        let facing = if i < 11 { 0 } else { 180 };
        let root = Pose3d {
            pos: at(place(i)),
            rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(facing)),
        };
        let body = player.run(frame as u32 + 7 * i as u32);
        body.draw(
            100 + i as u32,
            root,
            Vec3Fx::ONE,
            player.mesh,
            &player.rig,
            &mut list,
        );
    }
    list
}
