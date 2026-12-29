//! A speed test with no window: every section's scene drawn offscreen at a phone's size, as fast as this computer can. It
//! compares scenes and settings with each other. It says nothing about a phone's own speed.

use super::{SpeedDevice, SpeedFrame, SpeedLog, SpeedReport, SpeedTest, WARM_UP_NS};
use crate::drawing::{Forced, Governor};
use crate::plans::Plans;
use game::d3::DrawList3d;
use game::platform::Platform;
use game::progress::DrawCtx;
use game::session::Session;
use game::speed_test::SECTION;
use game::{DrawList, Game};
use render::compose::Composer;
use render::gpu::Gpu;
use render::pipeline::OFFSCREEN_FORMAT;
use std::collections::VecDeque;
use web_time::Instant;

/// An iPhone 17 Pro held sideways, in pixels.
pub const SIZE: [u32; 2] = [2622, 1206];

/// Frames the GPU is given ahead.
const AHEAD: usize = 3;
/// Frames at the start of a section that make its meshes and pipelines and do not count, while the GPU's times for the
/// section before it come in.
const WARM_UP_FRAMES: u64 = 10;

/// One tick in this many is drawn by [`measure`].
const EVERY: u32 = 6;
/// The longest a section may take on average, in seconds of play. The engine's own longest takes one minute.
const LONGEST_SECTION: u32 = 120;

/// Runs a game's whole speed test. An error if it has no sections, or has not ended after two minutes of play for each.
pub fn measure<G: Game>(
    session: &mut Session<G>,
    test: SpeedTest,
    size: [u32; 2],
) -> anyhow::Result<SpeedReport> {
    let sections = u32::try_from(test.sections.len()).unwrap_or(u32::MAX);
    anyhow::ensure!(
        sections > 0,
        "{} has no speed test: name its sections with Play::speed_test (docs/speed-test.md)",
        G::NAME
    );
    let seconds = sections.saturating_mul(LONGEST_SECTION);
    let most_ticks = seconds.saturating_mul(G::TICK_RATE.max(1));
    let report = run(session, test, size, EVERY, most_ticks)?;
    anyhow::ensure!(
        report.finished,
        "{}'s speed test did not end within {seconds} seconds of play: call ctx.speed_done() after its last section \
         ({} of {sections} ended)",
        G::NAME,
        report.sections.len()
    );
    Ok(report)
}

/// Plays `session` from where it is until its speed test is done, or for `most_ticks`, drawing one tick in `every`. The
/// report's `frame_ms` is the sum of the processor's and the GPU's time, since nothing waits for a screen.
pub fn run<G: Game>(
    session: &mut Session<G>,
    test: SpeedTest,
    size: [u32; 2],
    every: u32,
    most_ticks: u32,
) -> anyhow::Result<SpeedReport> {
    let gpu = Gpu::new_headless_timed()?;
    let mut composer = Composer::new(&gpu, OFFSCREEN_FORMAT, G::shaders(), None);
    composer.set_screen(game::ScreenSetup {
        screen: G::SCREEN,
        insets: [0; 4],
        phone: true,
    });
    composer.time_frames(&gpu);
    let target = render::pool::slot(&gpu, size);
    let mut log = SpeedLog::new(test);
    log.device = SpeedDevice {
        game: G::NAME.into(),
        engine: game::repro::ENGINE_VERSION.into(),
        adapter: gpu.adapter_summary(),
        pixels: size,
        screen_hz: None,
        optimized: !cfg!(debug_assertions),
    };
    let (mut lists, mut lists_3d) = (
        [DrawList::default(), DrawList::default()],
        [DrawList3d::new(), DrawList3d::new()],
    );
    let forced = Forced::from_env(|key| std::env::var(key).ok());
    let mut plans = Plans::new::<G>(session.state());
    let (mut gpu_ns, mut in_section) = (Vec::new(), 0);
    let mut on_their_way = VecDeque::new();
    for tick in 0..most_ticks {
        let started = Instant::now();
        session.step(&game::Inputs::default());
        lists.swap(0, 1);
        lists_3d.swap(0, 1);
        lists[1].clear();
        lists_3d[1].clear();
        let ctx = DrawCtx {
            platform: Platform::touch_screen(),
            tick,
            shapes_3d: crate::drawing::shapes_3d::<G>(),
            ..DrawCtx::plain()
        };
        G::draw_with(session.state(), &ctx, &mut lists[1]);
        G::draw_3d_with(session.state(), &ctx, &mut lists_3d[1]);
        plans.advance::<G>(session.state());
        if session.events().iter().any(|e| e.kind == SECTION) {
            in_section = 0;
        }
        if log.events(session.events()) {
            log.write()?;
        }
        if log.report().finished {
            break;
        }
        if tick % every.max(1) != 0 {
            continue;
        }
        let frame = plans.frame_3d::<G>(
            session.state(),
            [&lists[0], &lists[1]],
            [&lists_3d[0], &lists_3d[1]],
            tick,
            0.5,
        );
        composer.set_detail(forced.detail(G::drawing(session.state()), &Governor::default()));
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        composer.draw(&gpu, &mut encoder, &target.view, size, &frame);
        on_their_way.push_back(gpu.queue.submit([encoder.finish()]));
        let cpu_ns = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        // The GPU always has frames waiting: left idle in between it slows down, and a light scene looks heavy.
        if on_their_way.len() > AHEAD {
            gpu.device.poll(wgpu::PollType::Wait {
                submission_index: on_their_way.pop_front(),
                timeout: None,
            })?;
        }
        composer.take_gpu_times(&gpu, &mut gpu_ns);
        let worked = cpu_ns + gpu_ns.iter().sum::<u64>();
        in_section += 1;
        log.frame(&SpeedFrame {
            interval_ns: match in_section > WARM_UP_FRAMES {
                true => worked,
                false => WARM_UP_NS / WARM_UP_FRAMES,
            },
            cpu_ns,
            gpu_ns: &gpu_ns,
            drawn: composer.detail().name(),
            ..SpeedFrame::default()
        });
        gpu_ns.clear();
    }
    Ok(log.report())
}
