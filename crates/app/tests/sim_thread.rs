use app::clock::TickClock;
use app::sim_thread::{Draw, SimThread, TickScheduler};
use sim::{CpuSim, Simulator, Threads, load_scenario};

const MS: u64 = 1_000_000;

fn minimal() -> (sim::Scenario, sim::Resolved) {
    let s = load_scenario(include_str!("data/minimal.json")).unwrap();
    let r = s.validate().unwrap();
    (s, r)
}

#[test]
fn prev_horde_is_the_horde_before_the_last_tick() {
    let (s, r) = minimal();
    let mut sim = CpuSim::new(&r, Threads::Single);
    assert_eq!(sim.prev_horde(), &sim.world().horde);
    for _ in 0..30 {
        let before = sim.world().horde.clone();
        sim.tick(s.input_at(sim.tick_index()));
        assert_eq!(sim.prev_horde(), &before);
    }
}

#[test]
fn ticks_on_the_sim_thread_give_the_same_hashes() {
    let (s, r) = minimal();
    let mut direct = CpuSim::new(&r, Threads::Single);
    let want: Vec<_> = (0..42)
        .map(|_| direct.tick(s.input_at(direct.tick_index())))
        .collect();
    let thread = SimThread::spawn();
    let mut sim = CpuSim::new(&r, Threads::Single);
    let mut got = Vec::new();
    while got.len() < want.len() {
        let inputs = (0..3)
            .map(|i| s.input_at(sim.tick_index() + i))
            .collect::<Vec<_>>();
        thread.dispatch(sim, inputs);
        let done = loop {
            if let Some(d) = thread.try_collect() {
                break d;
            }
            std::thread::yield_now();
        };
        got.extend(done.ticks.iter().map(|t| t.0));
        sim = done.sim;
    }
    assert_eq!(got, want);
    assert_eq!(sim.state_hash(), direct.state_hash());
}

/// Drives the scheduler with a fake clock and a fake sim whose batches take `tick_ns` per tick. Returns the ticks
/// completed, the ticks the clock made due, and the scheduler. Each frame takes `frame_ns` whatever the sim is doing, which holds only if no plan ever waits.
fn drive(frame_ns: u64, tick_ns: u64, frames: u32) -> (u32, u32, TickScheduler) {
    let mut clock = TickClock::with_max_ticks(60, 2);
    let mut sched = TickScheduler::new(2);
    let (mut now, mut busy_until, mut completed, mut due_total) = (0u64, None::<u64>, 0u32, 0u32);
    for _ in 0..frames {
        let (due, _) = clock.advance(frame_ns);
        due_total += due;
        now += frame_ns;
        let home = match busy_until {
            Some(t) if now < t => false,
            _ => {
                busy_until = None;
                true
            }
        };
        let plan = sched.plan(due, false, home);
        assert!(plan.dispatch <= 2);
        if home {
            assert_eq!(plan.draw, Draw::Rebuild);
        } else {
            assert_eq!(
                plan.draw,
                Draw::Repeat,
                "a busy sim must not hold the frame"
            );
            assert_eq!(plan.dispatch, 0, "only one batch is ever in flight");
        }
        if plan.dispatch > 0 {
            busy_until = Some(now + tick_ns * u64::from(plan.dispatch));
            completed += plan.dispatch;
        }
    }
    (completed, due_total, sched)
}

#[test]
fn a_frame_never_waits_on_a_running_tick() {
    // 1M entities under load: 541 ms ticks, 5 ms frames, 3 s of wall time.
    let (completed, due, sched) = drive(5 * MS, 541 * MS, 600);
    assert!((5..=7).contains(&completed), "completed {completed}");
    assert!(sched.pending() <= 2);
    assert_eq!(completed + sched.pending() + sched.dropped(), due);
}

#[test]
fn a_fast_sim_keeps_full_speed() {
    let (completed, due, sched) = drive(16 * MS, MS, 120);
    assert_eq!(sched.dropped(), 0);
    assert_eq!(completed + sched.pending(), due);
    assert!(sched.pending() <= 1);
}

#[test]
fn pausing_queues_no_ticks() {
    let mut sched = TickScheduler::new(2);
    let plan = sched.plan(2, true, true);
    assert_eq!((plan.draw, plan.dispatch), (Draw::Rebuild, 0));
    assert_eq!(sched.pending(), 0);
    let plan = sched.plan(1, false, true);
    assert_eq!(plan.dispatch, 1);
}
