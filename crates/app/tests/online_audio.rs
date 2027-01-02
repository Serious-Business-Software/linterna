use audio::NullBackend;
use fixed::{Fx, Vec2Fx};
use game::session::Session;
use game::{Event, EventPosition, EventPositions, EventPositions3d, Game};
use netplay::lobby::MemoryRelay;
use netplay::online::{OnlineMatch, OnlineOptions, OnlinePhase};
use netplay::{DelayPolicy, InputScript, TickEventsAt};
use pong::{Pong, PongConfig};
use runtime::plans::play_frame_audio;

const TARGET: u32 = 600;

fn options(name: &str, mut rng: u64) -> OnlineOptions {
    OnlineOptions {
        name: name.into(),
        config: serde_json::to_value(PongConfig::default()).unwrap(),
        seed: 7,
        delay: DelayPolicy::Fixed(2),
        random: Box::new(move || {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            rng
        }),
    }
}

fn advance(m: &mut OnlineMatch<Pong>, now: u64, script: &InputScript) {
    let mut tick = m.ticks().map_or(0, |(tick, _)| tick);
    let slot = m.owned_mask().trailing_zeros() as usize;
    m.frame(now, 16_666_667, &mut |_| {
        let input = script.at(tick, slot);
        tick += 1;
        vec![input]
    });
}

fn collect(m: &mut OnlineMatch<Pong>, output: &mut Vec<TickEventsAt>) {
    for batch in m.take_confirmed_events() {
        assert!(batch.confirmed);
        assert!(
            m.ticks()
                .unwrap()
                .1
                .is_some_and(|confirmed| batch.tick <= confirmed)
        );
        assert_eq!(
            batch.tick as usize,
            output.len(),
            "batches arrive once in tick order"
        );
        output.push(batch);
    }
    assert!(
        m.take_confirmed_events().is_empty(),
        "a second drain must be empty"
    );
}

#[test]
fn online_members_can_play_the_same_confirmed_pong_sounds_once() {
    let mut relay = MemoryRelay::new(3);
    let script = InputScript::new(11);
    let mut host = OnlineMatch::<Pong>::host(&mut relay, options("Ada", 1)).unwrap();
    for frame in 0..10 {
        let now = frame * 16;
        relay.set_now(now);
        advance(&mut host, now, &script);
        if matches!(host.phase(), OnlinePhase::Waiting { .. }) {
            break;
        }
    }
    assert!(host.take_confirmed_events().is_empty());
    let OnlinePhase::Waiting { code } = host.phase() else {
        panic!("expected a join code, got {:?}", host.phase());
    };
    let mut guest = OnlineMatch::<Pong>::join(&mut relay, code, options("Grace", 2)).unwrap();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let mut delay_from = None;
    let mut speculative = false;
    let mut rolled_back = false;
    for frame in 1..3000 {
        let now = frame * 16;
        relay.set_now(now);
        advance(&mut host, now, &script);
        collect(&mut host, &mut a);
        rolled_back |= host
            .status()
            .is_some_and(|status| status.last_rollback_depth > 0);
        if delay_from.is_none() && a.len() >= 60 && b.len() >= 60 {
            delay_from = Some(frame);
        }
        if delay_from.is_some_and(|start| frame < start + 24) {
            if let Some((current, Some(confirmed))) = host.ticks() {
                speculative |= current > confirmed + 1;
                assert_eq!(a.len(), confirmed as usize + 1);
            }
        } else {
            advance(&mut guest, now, &script);
            collect(&mut guest, &mut b);
        }
        if a.len() >= TARGET as usize && b.len() >= TARGET as usize {
            break;
        }
    }

    assert!(
        speculative,
        "the host predicted ticks while the guest was delayed"
    );
    assert!(
        rolled_back,
        "the host resimulated when the guest's inputs arrived"
    );
    let replay = host.record().expect("confirmed replay");
    assert!(a.len() >= TARGET as usize && b.len() >= TARGET as usize);
    let mut session = Session::<Pong>::from_replay(&replay, 60).unwrap();
    let mut player = app::registry::pong_audio_player(NullBackend::recording()).unwrap();
    let mut reference = app::registry::pong_audio_player(NullBackend::recording()).unwrap();
    let mut frames = app::online_window::OnlineFrameBuf::new();
    let size = [1280, 720];
    for inputs in replay.inputs.iter().take(TARGET as usize) {
        let tick = session.tick_index();
        session.step(inputs);
        let batch = &a[tick as usize];
        assert_eq!(batch, &b[tick as usize]);
        assert_eq!(batch.events, session.events());
        assert_eq!(&batch.positions, session.event_positions());
        assert_eq!(&batch.positions_3d, session.event_positions_3d());
        let frame = frames.frame::<Pong>(session.state(), session.tick_index());
        play_frame_audio(
            &mut player,
            &frame,
            size,
            [(&batch.events[..], &batch.positions, &batch.positions_3d)],
        );
        let listener = render::plan::listener_camera(frame.plan, &frame.view, size);
        reference.handle_events_at(
            session.events(),
            session.event_positions(),
            listener.center,
            listener.half_extent_units[0],
        );
    }
    assert!(
        reference
            .backend()
            .recorded()
            .iter()
            .any(|command| command.sound == "score")
    );
    assert_eq!(player.backend().recorded(), reference.backend().recorded());
}

#[test]
fn one_frame_plays_all_queued_ticks_in_order_with_their_positions() {
    let state = Pong::init(&PongConfig::default(), 7).unwrap();
    let mut frames = app::online_window::OnlineFrameBuf::new();
    let frame = frames.frame::<Pong>(&state, 0);
    let config = audio::AudioConfig::from_json(
        r#"{
        "sounds": { "score": "score.wav", "paddle_hit": "paddle_hit.wav" },
        "events": {
            "score": { "sound": "score", "falloff": { "inner": 2, "outer": 20 } },
            "paddle_hit": { "sound": "paddle_hit", "falloff": { "inner": 2, "outer": 20 } }
        }
    }"#,
    )
    .unwrap();
    let mut player = audio::AudioPlayer::new(NullBackend::recording(), config);
    let sounds = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../pong/assets");
    player.load_sounds_from_dir(&sounds).unwrap();
    let score = [Event {
        kind: "score",
        id: 0,
        value: 1,
    }];
    let hit = [Event {
        kind: "paddle_hit",
        id: 0,
        value: 1,
    }];
    let position = |x| {
        EventPosition(
            frame
                .view
                .center
                .offset(Vec2Fx::new(Fx::from_int(x), Fx::ZERO)),
        )
    };
    let left = EventPositions::from([(0, position(-10))]);
    let right = EventPositions::from([(0, position(10))]);
    let no_3d = EventPositions3d::new();

    play_frame_audio(
        &mut player,
        &frame,
        [1280, 720],
        [
            (score.as_slice(), &left, &no_3d),
            (hit.as_slice(), &right, &no_3d),
        ],
    );

    let [first, second] = player.backend().recorded() else {
        panic!("expected two sound commands");
    };
    assert_eq!(first.sound, "score");
    assert_eq!(second.sound, "paddle_hit");
    assert!(first.pan < 0.0 && second.pan > 0.0, "{first:?}, {second:?}");
}
