use xtask::gate::remote::{Mode, mode, parse_config};

fn shipped_config() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("gate.toml");
    std::fs::read_to_string(path).expect("xtask/gate.toml exists")
}

#[test]
fn the_shipped_config_runs_gates_on_modal() {
    let text = shipped_config();
    assert_eq!(parse_config(&text), Ok(true), "{text}");
    assert_eq!(mode(false, false, Some(&text)), Ok(Mode::Remote));
    assert_eq!(
        mode(false, true, Some(&text)),
        Ok(Mode::Local { forced: true })
    );
}
