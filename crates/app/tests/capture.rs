use app::capture::capture;
use app::cli::CameraMode;
use sim::{CpuSim, Threads, load_scenario, run};

fn scenario() -> sim::Scenario {
    load_scenario(include_str!("data/minimal.json")).unwrap()
}

#[test]
fn capturing_twice_gives_identical_pixels_and_the_simulators_hash() {
    let s = scenario();
    let (a, info_a) = capture(&s, 30, [640, 360], CameraMode::Arena, Threads::Single).unwrap();
    let (b, info_b) = capture(&s, 30, [640, 360], CameraMode::Arena, Threads::Multi).unwrap();
    assert_eq!((a.width, a.height), (640, 360));
    assert_eq!(a.pixels, b.pixels);
    let mut sim = CpuSim::new(&s.validate().unwrap(), Threads::Single);
    let hashes = run(&mut sim, &s, 30);
    assert_eq!(info_a.hash, *hashes.last().unwrap());
    assert_eq!(info_a.hash, info_b.hash);
    assert_eq!(info_a.tick, 30);
    assert!(info_a.alive > 0);
}

#[test]
fn a_capture_larger_than_any_window_succeeds() {
    let (img, _) = capture(
        &scenario(),
        5,
        [4096, 2304],
        CameraMode::Follow,
        Threads::Single,
    )
    .unwrap();
    assert_eq!((img.width, img.height), (4096, 2304));
    assert_eq!(img.pixels.len(), 4096 * 2304 * 4);
}

#[test]
fn the_json_line_has_tick_hash_path_and_alive() {
    let (_, info) = capture(&scenario(), 3, [64, 64], CameraMode::Arena, Threads::Single).unwrap();
    let v = info.to_json("out.png");
    assert_eq!(v["tick"], 3);
    assert_eq!(v["path"], "out.png");
    assert_eq!(v["hash"].as_str().unwrap().len(), 16);
    assert!(v["alive"].is_u64());
}

#[test]
fn check_size_rejects_what_the_gpu_cannot_hold() {
    use app::capture::check_size;
    assert!(check_size([4096, 2304], 16384, 256 << 20).is_ok());
    let wide = check_size([20000, 100], 16384, 256 << 20)
        .unwrap_err()
        .to_string();
    assert!(wide.contains("maximum texture size"), "{wide}");
    let big = check_size([16384, 16384], 16384, 256 << 20)
        .unwrap_err()
        .to_string();
    assert!(big.contains("readback buffer"), "{big}");
}

#[test]
fn a_capture_above_the_texture_limit_is_an_error_not_a_panic() {
    let err = capture(
        &scenario(),
        1,
        [1_000_000, 10],
        CameraMode::Arena,
        Threads::Single,
    )
    .err()
    .expect("must fail");
    assert!(err.to_string().contains("maximum texture size"), "{err}");
}
