/// The remote gate's Linux image must carry the native headers the workspace's desktop crates build against:
/// ALSA for audio output and udev for gamepads, or every remote gate of a commit that uses them fails to compile.
#[test]
fn the_gate_image_installs_the_audio_and_gamepad_headers() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("modal/gate.py");
    let gate_py = std::fs::read_to_string(&path).expect("xtask/modal/gate.py is readable");
    let apt = gate_py
        .lines()
        .find(|l| l.contains(".apt_install("))
        .expect("gate.py installs apt packages");
    for package in ["pkg-config", "libasound2-dev", "libudev-dev"] {
        assert!(
            apt.contains(&format!("\"{package}\"")),
            "{package} is missing from: {apt}"
        );
    }
}
