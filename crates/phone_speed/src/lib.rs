//! Measures how fast a phone draws 3D (`docs/speed-test.md`): nine sections that play by themselves in about two and a
//! half minutes. They are the same every time, so two builds, two phones or two settings can be compared.

#![forbid(unsafe_code)]

pub mod scene;

use linterna::game::render::{HudResolution, Resolution, Scale};
use linterna::prelude::*;
use linterna::skel3d::{Skeleton3d, SkeletonData3d};
use scene::{COURTYARD, Scene};
use serde::{Deserialize, Serialize};

const SECOND: u32 = 60;
/// The pixels of an iPhone 17 Pro held sideways, which the smaller sizes are shares of.
const PIXELS: [u32; 2] = [2622, 1206];

/// Every section: its name, how many seconds it takes and what it draws.
pub const SECTIONS: [(&str, u32, Scene); 9] = [
    (
        "small",
        10,
        Scene {
            blocks: 12,
            props: 2,
            figures: 1,
            lamps: 0,
            ..COURTYARD
        },
    ),
    ("courtyard", 10, COURTYARD),
    (
        "no shadows",
        10,
        Scene {
            shadows: false,
            ..COURTYARD
        },
    ),
    (
        "no glow",
        10,
        Scene {
            finish: false,
            ..COURTYARD
        },
    ),
    (
        "size 75%",
        10,
        Scene {
            size: 75,
            ..COURTYARD
        },
    ),
    (
        "size 50%",
        10,
        Scene {
            size: 50,
            ..COURTYARD
        },
    ),
    (
        "seven lamps",
        10,
        Scene {
            lamps: 7,
            ..COURTYARD
        },
    ),
    (
        "crowd",
        10,
        Scene {
            blocks: 600,
            figures: 24,
            ..COURTYARD
        },
    ),
    ("one minute", 60, COURTYARD),
];

/// The sections' names, for `linterna::Play::speed_test`.
pub const NAMES: [&str; SECTIONS.len()] = {
    let mut names = [""; SECTIONS.len()];
    let mut i = 0;
    while i < names.len() {
        names[i] = SECTIONS[i].0;
        i += 1;
    }
    names
};

/// How long the whole test takes, in ticks.
pub fn length() -> u32 {
    SECTIONS.iter().map(|s| s.1 * SECOND).sum()
}

/// The section at `tick` and whether it starts there; `None` at the end.
pub fn section_at(tick: u32) -> Option<(usize, bool)> {
    let mut start = 0;
    for (i, (_, seconds, _)) in SECTIONS.iter().enumerate() {
        if tick < start + seconds * SECOND {
            return Some((i, tick == start));
        }
        start += seconds * SECOND;
    }
    None
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PhoneSpeedConfig {}

#[derive(Clone, Debug, Serialize)]
pub struct PhoneSpeedState {
    pub tick: u32,
    rig: SkeletonData3d,
    walker: Skeleton3d,
}

pub struct PhoneSpeed;

fn invalid(problem: impl ToString) -> ConfigError {
    ConfigError::Invalid {
        field: "models".into(),
        problem: problem.to_string(),
    }
}

impl Game for PhoneSpeed {
    type Config = PhoneSpeedConfig;
    type State = PhoneSpeedState;
    const NAME: &'static str = "phone_speed";
    const TICK_RATE: u32 = SECOND;
    const TOUCH: TouchMode = TouchMode::Pointer;

    fn init(_: &Self::Config, _: u32) -> Result<Self::State, ConfigError> {
        let model = linterna::assets3d::model::ModelAsset3d::decode_l3d(scene::MODELS.blobs[1])
            .map_err(invalid)?;
        let rig = SkeletonData3d::from_model(&model).map_err(invalid)?;
        let mut walker = Skeleton3d::new();
        if let Some(clip) = rig.clip_id("run") {
            walker.anim.play(0, clip, true);
        }
        Ok(PhoneSpeedState {
            tick: 0,
            rig,
            walker,
        })
    }

    fn tick(state: &mut Self::State, _: &Inputs, ctx: &mut TickCtx) {
        match section_at(state.tick) {
            Some((section, true)) => ctx.speed_section(section as u32),
            None if state.tick == length() => ctx.speed_done(),
            _ => {}
        }
        state.walker.step(&state.rig, SECOND, &mut Vec::new());
        state.tick += 1;
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        h.write_u32(state.tick);
    }

    fn draw_3d(state: &Self::State, out: &mut DrawList3d) {
        // At the end the results stand over the smallest scene, so that the phone can cool down.
        let section = section_at(state.tick).map_or(0, |(section, _)| section);
        scene::draw(state, SECTIONS[section].2, out);
    }

    fn render(state: &Self::State, plan: &mut RenderPlan) {
        let size = section_at(state.tick).map_or(50, |(section, _)| SECTIONS[section].2.size);
        if size < 100 {
            plan.resolution(Resolution::Fixed {
                size: PIXELS.map(|side| (side * size / 100) as u16),
                scale: Scale::Fit,
                hud: HudResolution::Native,
            });
        }
    }
}

/// Runs the test in a window.
#[cfg(feature = "window")]
pub fn play() -> anyhow::Result<()> {
    linterna::play::<PhoneSpeed>(PhoneSpeedConfig::default())
        .speed_test(&NAMES)
        .run()
}
