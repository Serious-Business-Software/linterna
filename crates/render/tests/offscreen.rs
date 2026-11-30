use fixed::{Fx, WorldPos};
use render::gpu::Gpu;
use render::instance::SpriteInstance;
use render::pipeline::{OFFSCREEN_FORMAT, SpriteRenderer, render_offscreen};
use render::present::Camera;

const ORIGIN: WorldPos = WorldPos {
    chunk: [0, 0],
    local: [Fx::ZERO, Fx::ZERO],
};

fn camera() -> Camera {
    Camera {
        center: ORIGIN,
        half_extent_units: [16.0, 16.0],
    }
}

fn srgb_byte(linear: f64) -> u8 {
    let s = if linear <= 0.0031308 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}

fn close(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2)
}

fn clear_pixel() -> [u8; 4] {
    [srgb_byte(0.05), srgb_byte(0.05), srgb_byte(0.08), 255]
}

fn setup() -> (Gpu, SpriteRenderer) {
    let gpu = Gpu::new_headless().expect("gpu");
    let renderer = SpriteRenderer::new(&gpu, OFFSCREEN_FORMAT);
    (gpu, renderer)
}

#[test]
fn an_enemy_draws_red_at_the_centre_over_the_clear_colour() {
    let (gpu, mut r) = setup();
    let enemy = SpriteInstance::new([0.0, 0.0], 0, 0, 0, 64);
    let image = render_offscreen(&gpu, &mut r, [256, 256], &camera(), &[enemy]).unwrap();
    let c = image.pixel(128, 128);
    assert_eq!(c[3], 255);
    assert!(
        c[0] > 150 && c[0] > c[1] + 80 && c[0] > c[2] + 80,
        "centre {c:?} should be red"
    );
    assert!(
        close(image.pixel(0, 0), clear_pixel()),
        "corner {:?} vs {:?}",
        image.pixel(0, 0),
        clear_pixel()
    );
    assert!(close(image.pixel(255, 255), clear_pixel()));
}

#[test]
fn an_empty_list_renders_only_the_clear_colour() {
    let (gpu, mut r) = setup();
    let image = render_offscreen(&gpu, &mut r, [64, 48], &camera(), &[]).unwrap();
    assert!(
        image
            .pixels
            .chunks(4)
            .all(|p| close([p[0], p[1], p[2], p[3]], clear_pixel()))
    );
}

#[test]
fn only_a_player_instance_draws_a_player_coloured_centre() {
    let (gpu, mut r) = setup();
    let player = SpriteInstance::new([0.0, 0.0], 1, 0, 0, 64);
    let image = render_offscreen(&gpu, &mut r, [256, 256], &camera(), &[player]).unwrap();
    let c = image.pixel(128, 128);
    assert!(
        c[2] > 150 && c[1] > 100 && c[0] < 100,
        "centre {c:?} should be cyan"
    );
}

#[test]
fn the_same_input_renders_identically_and_the_grown_buffer_is_reused() {
    let (gpu, mut r) = setup();
    let many: Vec<SpriteInstance> = (0..3000)
        .map(|i| {
            SpriteInstance::new(
                [(i % 30) as f32 - 15.0, (i / 100) as f32 - 15.0],
                0,
                (i % 4) as u8,
                0,
                8,
            )
        })
        .collect();
    let a = render_offscreen(&gpu, &mut r, [128, 128], &camera(), &many).unwrap();
    let b = render_offscreen(&gpu, &mut r, [128, 128], &camera(), &many).unwrap();
    let one = [SpriteInstance::new([0.0, 0.0], 0, 0, 0, 64)];
    let small = render_offscreen(&gpu, &mut r, [64, 64], &camera(), &one).unwrap();
    let (gpu2, mut fresh) = setup();
    assert_eq!(
        small,
        render_offscreen(&gpu2, &mut fresh, [64, 64], &camera(), &one).unwrap()
    );
    assert_eq!(a, b);
    assert!(
        a.pixels
            .chunks(4)
            .any(|p| !close([p[0], p[1], p[2], p[3]], clear_pixel()))
    );
}

#[test]
fn a_png_round_trips_the_size() {
    let (gpu, mut r) = setup();
    let image = render_offscreen(
        &gpu,
        &mut r,
        [100, 60],
        &camera(),
        &[SpriteInstance::new([0.0, 0.0], 0, 0, 0, 64)],
    )
    .unwrap();
    let path =
        std::env::temp_dir().join(format!("render-offscreen-test-{}.png", std::process::id()));
    image.write_png(&path).unwrap();
    let reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()))
        .read_info()
        .unwrap();
    assert_eq!((reader.info().width, reader.info().height), (100, 60));
}

/// Writes a small synthetic scene for a human to look at.
#[test]
fn write_the_sample_scene() {
    let (gpu, mut r) = setup();
    let mut scene = Vec::new();
    for i in 0..60u32 {
        let a = i as f32 * 0.7;
        scene.push(SpriteInstance::new(
            [
                a.cos() * (4.0 + i as f32 * 0.2),
                a.sin() * (4.0 + i as f32 * 0.2),
            ],
            0,
            (i % 4) as u8,
            0,
            14,
        ));
    }
    scene.push(SpriteInstance::new([0.0, 0.0], 1, 1, 0, 32));
    let image = render_offscreen(&gpu, &mut r, [512, 512], &camera(), &scene).unwrap();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/r3-sample.png");
    image.write_png(&path).unwrap();
}
