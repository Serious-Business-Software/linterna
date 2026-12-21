//! The software canvas against pixels worked out by hand: which pixels a triangle fills, clips, textures and
//! blending.

use game::{BlendMode, Rgba};
use port::soft::SoftCanvas;
use port::{Canvas, TextureId, Triangles, Vertex};
use render_core::image::RgbaImage;

const WHITE: [f32; 4] = [1.0; 4];
const BLACK: Rgba = Rgba::new(0, 0, 0, 255);

fn vertex(pos: [f32; 2], uv: [f32; 2], color: [f32; 4]) -> Vertex {
    Vertex { pos, uv, color }
}

/// The two triangles of the box from `a` to `b`, showing `uv` texels from the texture's corner.
fn quad(a: [f32; 2], b: [f32; 2], uv: [f32; 2], color: [f32; 4]) -> Vec<Vertex> {
    let at = |x: usize, y: usize| {
        let pos = [[a[0], b[0]][x], [a[1], b[1]][y]];
        vertex(pos, [uv[0] * x as f32, uv[1] * y as f32], color)
    };
    vec![at(0, 0), at(1, 0), at(1, 1), at(0, 0), at(1, 1), at(0, 1)]
}

fn draw(canvas: &mut SoftCanvas, size: [u32; 2], batches: &[Triangles]) -> RgbaImage {
    canvas.resize(size);
    canvas.begin(BLACK);
    for b in batches {
        canvas.triangles(b);
    }
    assert!(canvas.present().unwrap());
    canvas.read().unwrap()
}

fn batch(vertices: &[Vertex], clip: [u32; 4]) -> Triangles<'_> {
    Triangles {
        vertices,
        texture: None,
        clip,
        blend: BlendMode::Alpha,
    }
}

/// The red channel, row by row.
fn reds(image: &RgbaImage) -> Vec<Vec<u8>> {
    let row = |y| (0..image.width).map(|x| image.pixel(x, y)[0]).collect();
    (0..image.height).map(row).collect()
}

#[test]
fn a_box_fills_the_pixels_whose_centres_it_covers() {
    // 0.5 is the first pixel's centre: the left and top edges take it, the right and bottom edges do not.
    let v = quad([0.5, 0.5], [2.5, 1.5], [0.0; 2], WHITE);
    let image = draw(&mut SoftCanvas::new(), [4, 3], &[batch(&v, [0, 0, 4, 3])]);
    let want = vec![vec![255, 255, 0, 0], vec![0; 4], vec![0; 4]];
    assert_eq!(reds(&image), want);
}

#[test]
fn a_see_through_box_blends_once_everywhere_and_in_linear_light() {
    let half = [1.0, 1.0, 1.0, 0.5];
    let v = quad([0.0, 0.0], [8.0, 5.0], [0.0; 2], half);
    let image = draw(&mut SoftCanvas::new(), [8, 5], &[batch(&v, [0, 0, 8, 5])]);
    // Half of full light is 188 in sRGB, and the shared diagonal is not drawn twice.
    assert_eq!(reds(&image), vec![vec![188; 8]; 5]);
    assert_eq!(image.pixel(0, 0), [188, 188, 188, 255]);
}

#[test]
fn either_winding_draws_and_triangles_without_a_place_do_not() {
    let mut v = quad([0.0, 0.0], [2.0, 2.0], [0.0; 2], WHITE);
    v.swap(1, 2);
    let nowhere = [[f32::NAN, 0.0], [2.0, 0.0], [2.0, 2.0]].map(|p| vertex(p, [0.0; 2], WHITE));
    v.extend(nowhere);
    let image = draw(&mut SoftCanvas::new(), [3, 2], &[batch(&v, [0, 0, 3, 2])]);
    assert_eq!(reds(&image), vec![vec![255, 255, 0]; 2]);
}

#[test]
fn a_box_far_larger_than_the_picture_fills_it() {
    let v = quad([-1e30, -1e30], [1e30, f32::INFINITY], [0.0; 2], WHITE);
    let image = draw(&mut SoftCanvas::new(), [3, 2], &[batch(&v, [0, 0, 3, 2])]);
    assert_eq!(reds(&image), vec![vec![255; 3]; 2]);
}

#[test]
fn a_clip_cuts_and_may_reach_past_the_picture() {
    let v = quad([0.0, 0.0], [4.0, 3.0], [0.0; 2], WHITE);
    let image = draw(&mut SoftCanvas::new(), [4, 3], &[batch(&v, [2, 1, 90, 1])]);
    let want = vec![vec![0; 4], vec![0, 0, 255, 255], vec![0; 4]];
    assert_eq!(reds(&image), want);
}

#[test]
fn a_texture_shows_its_nearest_texels_tinted() {
    let mut canvas = SoftCanvas::new();
    let id = TextureId(7);
    let image = RgbaImage {
        width: 2,
        height: 1,
        pixels: vec![255, 255, 255, 255, 255, 0, 0, 0],
    };
    canvas.texture(id, &image).unwrap();
    let v = quad([0.0, 0.0], [4.0, 1.0], [2.0, 1.0], [0.5, 1.0, 1.0, 1.0]);
    let tinted = Triangles {
        texture: Some(id),
        ..batch(&v, [0, 0, 4, 1])
    };
    let picture = draw(&mut canvas, [4, 1], &[tinted]);
    // The second texel is fully see-through.
    let (shown, hidden) = ([188, 255, 255, 255], [0, 0, 0, 255]);
    let got: Vec<_> = (0..4).map(|x| picture.pixel(x, 0)).collect();
    assert_eq!(got, [shown, shown, hidden, hidden]);
    // A texture nobody gave draws nothing.
    let missing = Triangles {
        texture: Some(TextureId(8)),
        ..batch(&v, [0, 0, 4, 1])
    };
    assert_eq!(reds(&draw(&mut canvas, [4, 1], &[missing])), [[0; 4]]);
}

/// Fifteen pixels over ten texels: every third pixel's centre falls exactly between two texels, and rounding in the
/// arithmetic must not send neighbours different ways.
#[test]
fn a_sample_between_two_texels_goes_one_way_along_a_row() {
    let rows = (0..10u8).flat_map(|y| [[y * 20, 0, 0, 255]; 10]);
    let image = RgbaImage {
        width: 10,
        height: 10,
        pixels: rows.flatten().collect(),
    };
    let mut canvas = SoftCanvas::new();
    canvas.texture(TextureId(1), &image).unwrap();
    let mut v = Vec::new();
    for tile in 0..40 {
        let x = 7.0 + 15.0 * tile as f32;
        v.extend(quad([x, 33.0], [x + 15.0, 48.0], [10.0, 10.0], WHITE));
    }
    let tiles = Triangles {
        texture: Some(TextureId(1)),
        ..batch(&v, [0, 0, 640, 60])
    };
    let picture = draw(&mut canvas, [640, 60], &[tiles]);
    for (y, row) in reds(&picture)[33..48].iter().enumerate() {
        let texel = (2 * y as u32 + 1) * 10 / 30;
        assert_eq!(row[7..607], [texel as u8 * 20; 600], "row {y}");
    }
}

#[test]
fn corner_colours_blend_across_a_triangle() {
    let mut v = quad([0.0, 0.0], [4.0, 1.0], [0.0; 2], WHITE);
    for corner in &mut v {
        corner.color[3] = corner.pos[0] / 4.0;
    }
    let image = draw(&mut SoftCanvas::new(), [4, 1], &[batch(&v, [0, 0, 4, 1])]);
    // Alpha 1/8, 3/8, 5/8 and 7/8 of full light.
    assert_eq!(reds(&image), [[99, 165, 207, 240]]);
}

#[test]
fn blend_modes_follow_the_engine_and_a_plain_canvas_has_only_alpha() {
    let grey = [0.5, 0.5, 0.5, 1.0];
    let under = quad([0.0, 0.0], [1.0, 1.0], [0.0; 2], [0.25, 0.25, 0.25, 1.0]);
    let over = quad([0.0, 0.0], [1.0, 1.0], [0.0; 2], grey);
    let level = |canvas: &mut SoftCanvas, blend| {
        let top = Triangles {
            blend,
            ..batch(&over, [0, 0, 1, 1])
        };
        draw(canvas, [1, 1], &[batch(&under, [0, 0, 1, 1]), top]).pixel(0, 0)[0]
    };
    let mut canvas = SoftCanvas::new();
    assert!(canvas.blend_modes());
    // 0.5, 0.75, 0.125 and 0.625 of full light over a quarter.
    let modes = [
        BlendMode::Alpha,
        BlendMode::Add,
        BlendMode::Multiply,
        BlendMode::Screen,
    ];
    let got = modes.map(|m| level(&mut canvas, m));
    for (got, want) in got.into_iter().zip([188i32, 225, 99, 207]) {
        assert!((i32::from(got) - want).abs() <= 1, "{got} for {want}");
    }
    assert!(!SoftCanvas::plain().blend_modes());
}
