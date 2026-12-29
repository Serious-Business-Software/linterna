//! Ground that is dug, for tests of its picture, and the same ground as one mesh.
#![allow(dead_code)]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, CellSize3, DrawItem3d, DrawList3d, Environment3d, Field3, FieldDef3, FieldEdit3,
    FieldLook3d, GeneratedMesh3d, Light3dKind, Material3d, MeshData3d, Pose3d, Projection3d,
    Shape3, Sky3d, Tonemap3d,
};
use game::{Color, Rgba};
use render::readback::RgbaImage;

const SOIL: u8 = 0;
const ORE: u8 = 1;

pub fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

/// Ground 16 metres wide with ore in it, in 4 by 2 by 4 blocks.
pub fn ground() -> Field3 {
    let m = Fx::from_int;
    let ore = Shape3::ball(m(3)).at(v(3, -1, 2)).made_of(ORE);
    let hill = |r, x, z| Shape3::ball(m(r)).at(v(x, 1 - r, z));
    let hills = Shape3::ground(Fx::ZERO).union(hill(5, -3, 3), m(2));
    let hills = hills.union(hill(4, 4, -4), m(2)).made_of(SOIL);
    Field3::new(FieldDef3 {
        cell: CellSize3::Quarter,
        samples: [64, 32, 64],
        origin: WorldPos3::from_units(m(-8), m(-5), m(-8)),
        base: hills.inlay(ore),
        edited_chunks: 32,
    })
    .unwrap()
}

pub fn carve(field: &mut Field3, at: Vec3Fx, radius: i32) {
    let ball = Shape3::ball(Fx::ratio(radius, 10)).at(at);
    field.edit(&FieldEdit3::carve(ball)).unwrap();
}

pub fn look() -> FieldLook3d {
    let rgb = |r, g, b| Color::Rgba(Rgba::new(r, g, b, 255));
    FieldLook3d::colors(&[rgb(150, 110, 80), rgb(60, 160, 230)])
}

/// A camera above the ground, a low sun, and a sky in a color that nothing else has.
pub fn scene(eye: Vec3Fx, shadows: bool) -> DrawList3d {
    let mut list = DrawList3d::new();
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(50),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    list.set_camera(Camera3d::look_at(
        WorldPos3::ORIGIN.offset(eye),
        WorldPos3::ORIGIN,
        Vec3Fx::NEG_Z,
        projection,
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::new(255, 0, 255, 255))),
        tonemap: Tonemap3d::None,
        ..Environment3d::default()
    });
    let sun = DrawItem3d::Light {
        kind: Light3dKind::Directional {
            direction: v(3, -2, 0).normalize_or_zero(),
        },
        color: Color::White,
        intensity: Fx::from_int(2),
        shadows,
    };
    list.push(100, sun);
    list
}

pub fn item(field: &Field3, look: FieldLook3d) -> DrawItem3d {
    DrawItem3d::Field {
        field: field.clone(),
        look,
        cast_shadows: true,
    }
}

/// The whole surface of a field as one mesh.
pub fn as_mesh(field: &Field3) -> DrawItem3d {
    let (mut data, look) = (MeshData3d::default(), look());
    let [nx, ny, nz] = field.blocks();
    for i in 0..nx * ny * nz {
        let block = [i % nx, i / nx % ny, i / nx / ny];
        let (part, corner) = (field.surface(block), field.block_corner(block));
        let first = data.positions.len() as u32;
        data.positions
            .extend(part.points.iter().map(|p| corner + *p));
        data.normals.extend(part.normals);
        let colors = part.materials.iter().map(|m| look.color_of(*m));
        data.colors.extend(colors);
        let corners = part.triangles.into_flattened();
        data.indices.extend(corners.iter().map(|i| i + first));
    }
    DrawItem3d::GeneratedMesh {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        mesh: GeneratedMesh3d::new(data).unwrap(),
        material: Material3d {
            roughness: look.roughness,
            ..Material3d::pbr(Color::White)
        },
        textures: None,
        cast_shadows: true,
    }
}

/// How many pixels differ by more than a step of rounding.
pub fn different(a: &RgbaImage, b: &RgbaImage) -> usize {
    let pixels = a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4));
    pixels
        .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 2))
        .count()
}
