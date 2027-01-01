//! Every kind of thing that casts a shadow of the sun casts one of a lamp, and only when it is told to cast.

mod support {
    pub mod every_kind;
    pub mod lamp_casters;
    pub mod lamp_pictures;
    pub mod lamps;
    pub mod packed_ball;
}

use fixed::{Affine3, Fx, QuatFx, Vec3Fx};
use game::Color;
use game::d3::{
    Blob3, CellSize3, DrawItem3d, DrawList3d, Field3, FieldDef3, FieldLook3d, Primitive3d,
    RiggedMesh3d, Shape3, SkinWeights3d, TileExtrusionSpec,
};
use render::capture::Capturer;
use support::every_kind::Things;
use support::lamp_casters::{leant, push_flat};
use support::lamp_pictures::{Eye, strong};
use support::lamps::{at, block, camera, draw, grey, point, pose, scene, shadowed, spot, way};
use support::packed_ball::{BALLS, item};

const EYE: Eye = Eye([0, 90, 90], [0, 0, 0]);
/// Where the things are, and below them a place in their shadow and one beside it.
const HERE: [i32; 3] = [0, 25, 0];
const UNDER: [i32; 3] = [9, 0, 0];
const BESIDE: [i32; 3] = [32, 0, 0];

const ROUND: [&str; 10] = [
    "shape",
    "see-through shape",
    "packed model",
    "model in clusters",
    "skinned model",
    "generated mesh",
    "rigged mesh",
    "field",
    "blob",
    "tiles",
];

/// About 2 units wide, and above the middle of the floor.
fn push(list: &mut DrawList3d, things: &Things, which: usize, casts: bool) {
    let mut made = match which {
        0 | 1 => {
            let mut material = grey();
            if which == 1 {
                material = support::every_kind::glass();
            }
            DrawItem3d::Primitive {
                pose: pose(HERE),
                scale: Vec3Fx::splat(Fx::from_int(2)),
                shape: Primitive3d::Sphere,
                material,
                cast_shadows: true,
            }
        }
        2 | 4 | 5 => {
            let flat = [0, 0, 1, 0, 2, 3][which];
            let mut own = DrawList3d::new();
            push_flat(&mut own, things, (flat, 9), (HERE, true), false);
            let mut item = own.items()[0].2.clone();
            if let DrawItem3d::SkinnedMesh {
                skin_pose,
                morph_weights,
                ..
            } = &mut item
            {
                *skin_pose = list.push_skin_pose(&[Affine3::IDENTITY]);
                *morph_weights = list.push_morph_weights(&[]);
            }
            item
        }
        3 => item(BALLS[0], at(HERE), Fx::ONE, grey()),
        6 => {
            let mut own = DrawList3d::new();
            things.push(&mut own, 7);
            let DrawItem3d::GeneratedMesh { mesh, .. } = own.items()[0].2.clone() else {
                unreachable!()
            };
            // Its one bone carries it from far away to where it casts.
            let away = Affine3::from_trs(way([0, 0, 90]), QuatFx::IDENTITY, Vec3Fx::ONE);
            DrawItem3d::RiggedMesh {
                pose: leant([0, -65, 0], -90),
                scale: Vec3Fx::ONE,
                mesh: RiggedMesh3d::new(mesh, vec![SkinWeights3d::one(0); 4]).unwrap(),
                skin_pose: list.push_skin_pose(&[away]),
                material: game::d3::Material3d {
                    double_sided: true,
                    ..grey()
                },
                textures: None,
                cast_shadows: true,
            }
        }
        7 => DrawItem3d::Field {
            field: Field3::new(FieldDef3 {
                cell: CellSize3::Quarter,
                samples: [32, 32, 32],
                origin: at([-40, -15, -40]),
                base: Shape3::ball(Fx::ONE).at(way(HERE)),
                edited_chunks: 1,
            })
            .unwrap(),
            look: FieldLook3d::colors(&[Color::White]),
            cast_shadows: true,
        },
        8 => {
            let mut blob = Blob3::new(Fx::ratio(1, 10));
            blob.ball(Vec3Fx::ZERO, Fx::ONE, 0).unwrap();
            DrawItem3d::Blob {
                pose: pose(HERE),
                blob,
                colors: Vec::new(),
                material: grey(),
                cells: 24,
                cast_shadows: true,
            }
        }
        _ => DrawItem3d::TileExtrusion {
            spec: TileExtrusionSpec {
                revision: 1,
                origin: at([-10, 20, -10]),
                cols: 2,
                rows: 2,
                cell_size: Fx::ONE,
                step_height: Fx::ratio(1, 2),
                heights: vec![1; 4],
                materials: vec![grey()],
                cell_materials: vec![0; 4],
            },
            cast_shadows: true,
        },
    };
    match &mut made {
        DrawItem3d::Primitive { cast_shadows, .. }
        | DrawItem3d::Mesh { cast_shadows, .. }
        | DrawItem3d::SkinnedMesh { cast_shadows, .. }
        | DrawItem3d::GeneratedMesh { cast_shadows, .. }
        | DrawItem3d::RiggedMesh { cast_shadows, .. }
        | DrawItem3d::Field { cast_shadows, .. }
        | DrawItem3d::Blob { cast_shadows, .. }
        | DrawItem3d::TileExtrusion { cast_shadows, .. } => *cast_shadows = casts,
        _ => unreachable!(),
    }
    list.push(9, made);
}

#[test]
fn every_kind_of_thing_casts_from_every_kind_of_lamp() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let lamps = [
        spot([0, 60, 0], [0, 0, 0], 140, 45),
        point([0, 60, 0], 140),
        spot([0, 60, 0], [0, 0, 0], 140, 70),
    ];
    for (l, lamp) in lamps.iter().enumerate() {
        let mut shot = |which: Option<usize>, strength: i32, casts: bool| {
            let items = [strong(lamp, strength), block([0, -1, 0], [200, 2, 200])];
            let mut list = scene(camera(EYE.0, EYE.1), &items);
            if let Some(which) = which {
                push(&mut list, &things, which, casts);
            }
            let pixels = draw(&mut cap, &shadowed(&list, 8)).pixels;
            [UNDER, BESIDE].map(|place| EYE.green(&pixels, place))
        };
        let (dark, lit) = (shot(None, 0, true), shot(None, 40, true));
        assert!(lit[0] > dark[0] + 60 && lit[1] > dark[1] + 30);
        for (which, name) in ROUND.iter().enumerate() {
            let [under, beside] = shot(Some(which), 40, true);
            assert!(
                (under - dark[0]).abs() <= 1,
                "{name} under lamp {l}: {under}"
            );
            assert!(
                (beside - lit[1]).abs() <= 1,
                "{name} beside lamp {l}: {beside}"
            );
            let [under, _] = shot(Some(which), 40, false);
            assert!((under - lit[0]).abs() <= 1, "{name} may not cast: {under}");
        }
    }
}

#[test]
fn a_shadow_follows_the_bones_of_what_casts_it() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let items = [
        strong(&point([0, 60, 0], 140), 40),
        block([0, -1, 0], [200, 2, 200]),
    ];
    let mut shot = |along: i32| {
        let mut list = scene(camera(EYE.0, EYE.1), &items);
        let mut own = DrawList3d::new();
        push_flat(&mut own, &things, (2, 9), (HERE, true), false);
        let mut item = own.items()[0].2.clone();
        let DrawItem3d::SkinnedMesh {
            skin_pose,
            morph_weights,
            ..
        } = &mut item
        else {
            unreachable!()
        };
        let bone = Affine3::from_trs(way([along, 0, 0]), QuatFx::IDENTITY, Vec3Fx::ONE);
        *skin_pose = list.push_skin_pose(&[bone]);
        *morph_weights = list.push_morph_weights(&[]);
        list.push(9, item);
        let pixels = draw(&mut cap, &shadowed(&list, 8)).pixels;
        [UNDER, BESIDE].map(|place| EYE.green(&pixels, place))
    };
    let (here, there) = (shot(0), shot(19));
    assert!(here[0] + 60 < there[0], "{here:?} {there:?}");
    assert!(there[1] + 30 < here[1], "{here:?} {there:?}");
}
