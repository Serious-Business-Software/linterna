use web::restart_overrides;

#[test]
fn restart_accepts_a_scene_change_and_a_slider_override() {
    assert!(web::GAMES.contains(&"playground"));
    let sets = vec!["/scene=\"slide\"".into(), "/friction=80".into()];
    assert!(restart_overrides("playground", &sets).is_ok());
}

#[test]
fn restart_rejects_a_bad_scene_value_and_keeps_the_current_run() {
    assert!(restart_overrides("playground", &["/scene=\"nowhere\"".into()]).is_err());
    assert!(restart_overrides("playground", &["/gravity=99".into()]).is_err());
}

#[test]
fn restart_accepts_the_bullet_scene() {
    assert!(restart_overrides("playground", &["/scene=\"bullet\"".into()]).is_ok());
}
