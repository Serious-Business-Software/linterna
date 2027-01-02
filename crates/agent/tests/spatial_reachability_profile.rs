use agent::{Engine, ErrorCode, NoProgress, Registry, Response, entry, parse_command};
use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::SpatialWorld3d;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use serde_json::{Value, json};

struct Routes;

impl Game for Routes {
    type Config = ();
    type State = ();
    const NAME: &'static str = "reachability_routes";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }

    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}

    fn hash(_: &(), _: &mut StateHasher) {}

    fn spatial_3d(_: &(), out: &mut SpatialWorld3d) {
        // Two landings with a one-unit step, and a separate route with a 45-degree ramp.
        surface(out, 0, 0, 4, 0, 0);
        surface(out, 0, 4, 8, 1, 1);
        surface(out, 12, 0, 4, 0, 0);
        surface(out, 12, 4, 8, 0, 4);
        for (name, x, y, z) in [
            ("step_start", 2, 0, 2),
            ("step_end", 6, 1, 2),
            ("ramp_start", 2, 0, 14),
            ("ramp_end", 7, 3, 14),
        ] {
            out.push_landmark(
                name,
                WorldPos3::from_units(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z)),
                QuatFx::IDENTITY,
            );
        }
    }
}

fn surface(out: &mut SpatialWorld3d, z: i32, left: i32, right: i32, low: i32, high: i32) {
    let vertex = |x, y, z| Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z));
    let a = vertex(left, low, z);
    let b = vertex(left, low, z + 4);
    let c = vertex(right, high, z + 4);
    let d = vertex(right, high, z);
    out.push_nav_tri([a, b, c], true);
    out.push_nav_tri([a, c, d], true);
}

fn routes() -> (Engine, String) {
    let mut engine = Engine::new(Registry {
        entries: vec![entry::<Routes>("null", "reachability routes")],
    });
    let cmd = parse_command(r#"{"command":"open","game":"reachability_routes","seed":1}"#).unwrap();
    let Response::Opened { session, .. } = engine.execute(cmd, &NoProgress).unwrap() else {
        panic!("expected an open route fixture");
    };
    (engine, session)
}

fn profile(from: &str, to: &str, max_step: f64, max_slope_degrees: f64) -> Value {
    json!({
        "kind": "reachability_with_profile",
        "from_landmark": from,
        "to_landmark": to,
        "height": 1.8,
        "radius": 0.4,
        "max_step": max_step,
        "max_slope_degrees": max_slope_degrees,
    })
}

fn request(session: &str, checks: Vec<Value>) -> String {
    json!({"command":"spatial_check","session":session,"checks":checks}).to_string()
}

#[test]
fn the_step_limit_changes_which_landings_are_connected() {
    let (mut engine, session) = routes();
    let checks = vec![
        profile("step_start", "step_end", 1.0, 45.0),
        json!({"kind":"reachability","from_landmark":"step_start","to_landmark":"step_end"}),
        profile("step_start", "step_end", 0.5, 45.0),
        profile("step_start", "step_end", 1.0, 45.0),
    ];
    let cmd = parse_command(&request(&session, checks)).expect("accept a reachability profile");
    let Response::SpatialChecked { findings, .. } = engine.execute(cmd, &NoProgress).unwrap()
    else {
        panic!("expected a spatial check");
    };
    assert_eq!(findings.len(), 2, "{findings:?}");
    assert_eq!(findings[0].kind, "reachability");
    assert_eq!(findings[1].kind, "reachability_with_profile");
    assert_eq!(findings[1].measure, "unreachable");
    assert!(findings[1].message.contains("max step 0.5"), "{findings:?}");
}

#[test]
fn the_slope_limit_changes_whether_the_ramp_is_walkable() {
    let (mut engine, session) = routes();
    let checks = [45.1, 44.9, 45.1]
        .into_iter()
        .map(|slope| profile("ramp_start", "ramp_end", 0.0, slope))
        .collect();
    let cmd = parse_command(&request(&session, checks)).expect("accept a reachability profile");
    let Response::SpatialChecked { findings, .. } = engine.execute(cmd, &NoProgress).unwrap()
    else {
        panic!("expected a spatial check");
    };
    assert_eq!(findings.len(), 1, "{findings:?}");
    assert_eq!(findings[0].kind, "reachability_with_profile");
    assert!(
        findings[0].message.contains("max slope 44.9"),
        "{findings:?}"
    );
}

#[test]
fn out_of_range_movement_limits_return_bad_inputs() {
    let (mut engine, session) = routes();
    for (step, slope, field) in [
        (-0.1, 45.0, "max_step"),
        (32768.0, 45.0, "max_step"),
        (0.35, -1.0, "max_slope_degrees"),
        (0.35, 91.0, "max_slope_degrees"),
        (-1e-50, 45.0, "max_step"),
        (32767.0001, 45.0, "max_step"),
        (0.35, 90.000001, "max_slope_degrees"),
    ] {
        let check = profile("step_start", "step_end", step, slope);
        let cmd =
            parse_command(&request(&session, vec![check])).expect("parse the movement limits");
        let error = engine.execute(cmd, &NoProgress).expect_err(field);
        assert_eq!(error.code, ErrorCode::BadInputs);
        assert!(error.message.contains(field), "{error}");
    }
}

#[test]
fn profile_dimensions_are_validated_before_fixed_point_rounding() {
    let (mut engine, session) = routes();
    for (field, size) in [
        ("height", 32767.0001),
        ("radius", 32767.0001),
        ("height", 0.000001),
        ("radius", 0.000001),
    ] {
        let mut check = profile("step_start", "step_end", 1.0, 45.0);
        check[field] = json!(size);
        let cmd = parse_command(&request(&session, vec![check])).expect("parse the dimensions");
        let error = engine.execute(cmd, &NoProgress).expect_err(field);
        assert_eq!(error.code, ErrorCode::BadInputs);
        assert!(error.message.contains(field), "{error}");
    }
}
