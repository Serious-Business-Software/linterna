use game::a11y::{Announcement, Politeness, SoundSide};
use game::{Event, EventPosition, EventPositions, Fx, WorldPos};
use locale::{Catalog, Locale};
use ui::Strings;
use ui::a11y::{AnnouncementSpec, Announcer};

fn make_catalog() -> (Locale, Catalog) {
    let en = Locale::parse("en").unwrap();
    let mut catalog = Catalog::new(en.clone());
    catalog
        .load(
            en.clone(),
            "en.json",
            r#"{
                "door": "Door unlocked",
                "hit": "Unit {id} took {value} damage",
                "hit.left": "Unit {id} took {value} damage on your left",
                "hit.right": "Unit {id} took {value} damage on your right",
                "step": "Footsteps",
                "alert": "Health low",
                "ui.note": "UI notice",
                "a11y.dir.left": "{text} from the left"
            }"#,
        )
        .unwrap();
    (en, catalog)
}

fn ev(kind: &'static str, id: u32, value: i32) -> Event {
    Event { kind, id, value }
}

fn pos_at(index: usize, x: i32, y: i32) -> EventPositions {
    let mut p = EventPositions::default();
    p.insert(
        index,
        EventPosition(WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))),
    );
    p
}

#[test]
fn resolves_args_spatial_sides_overrides_and_ui_filter() {
    let (en, catalog) = make_catalog();
    let strings = Strings::new(Some(&catalog), &en);
    let mut announcer = Announcer::new([
        AnnouncementSpec::from(&Announcement::polite("door", "door").with_caption()),
        AnnouncementSpec::from(
            &Announcement::assertive("hit", "hit")
                .sides("hit.left", "hit.right")
                .range(1, 20),
        ),
        AnnouncementSpec {
            event: "step".into(),
            politeness: Politeness::Polite,
            key: "step".into(),
            key_left: None,
            key_right: None,
            fallback_text: Some("fallback step".into()),
            cooldown_ms: None,
            range: None,
            emit_caption: true,
        },
        AnnouncementSpec {
            event: "raw".into(),
            politeness: Politeness::Polite,
            key: String::new(),
            key_left: None,
            key_right: None,
            fallback_text: Some("Raw sound".into()),
            cooldown_ms: None,
            range: None,
            emit_caption: true,
        },
        AnnouncementSpec {
            event: "missing".into(),
            politeness: Politeness::Polite,
            key: "no.such.key".into(),
            key_left: None,
            key_right: None,
            fallback_text: Some("Should not hide missing".into()),
            cooldown_ms: None,
            range: None,
            emit_caption: true,
        },
    ]);
    assert!(announcer.handles("door"));
    assert!(!announcer.handles("ui.click"));

    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    let hw = Fx::from_int(10);
    let mut positions = pos_at(1, -5, 0);
    positions.insert(
        2,
        EventPosition(WorldPos::from_units(Fx::from_int(5), Fx::ZERO)),
    );
    positions.insert(
        3,
        EventPosition(WorldPos::from_units(Fx::from_int(-5), Fx::ZERO)),
    );
    let events = [
        ev("ui.click", 0, 0),
        ev("hit", 3, 12),
        ev("step", 0, 0),
        ev("step", 1, 0),
        ev("raw", 0, 0),
        ev("missing", 0, 0),
    ];
    let overrides = [
        None,
        None,
        Some(Ok(Some(SoundSide::Left))),
        Some(Ok(Some(SoundSide::Right))),
        None,
        Some(Err(())),
    ];

    announcer.observe(
        &events, &positions, origin, hw, &strings, &overrides, true, true,
    );
    let active = announcer.active();
    assert_eq!(active.len(), 4);
    assert_eq!(active[0].text, "Unit 3 took 12 damage on your left");
    assert_eq!(active[0].politeness, Politeness::Assertive);
    assert_eq!(active[0].side, Some(SoundSide::Left));
    // Custom a11y.dir.left template applies when key_left is None.
    assert_eq!(active[1].text, "Footsteps from the left");
    // Missing a11y.dir.right template falls back to English default.
    assert_eq!(active[2].text, "Footsteps to your right");
    // Empty key with fallback_text uses fallback without missing warning.
    assert_eq!(active[3].text, "Raw sound");
    assert!(strings.missing().is_empty());

    // side_overrides = Err(()) skips event completely.
    announcer.observe(
        &[ev("missing", 0, 0)],
        &EventPositions::default(),
        origin,
        hw,
        &strings,
        &[None],
        true,
        true,
    );
    assert_eq!(
        announcer.active().last().unwrap().text,
        "[missing: no.such.key]"
    );
    assert_eq!(strings.missing(), ["no.such.key"]);

    // Captions store base non-directional text capped at 3 newest entries.
    let caps = announcer.drain_captions();
    assert_eq!(
        caps,
        vec![
            ("Footsteps".to_string(), Some(SoundSide::Right)),
            ("Raw sound".to_string(), None),
            ("[missing: no.such.key]".to_string(), None),
        ]
    );
    assert!(announcer.drain_captions().is_empty());

    // Spatial range drops events beyond outer distance.
    let before = announcer.active().len();
    let far = pos_at(0, 20, 0);
    announcer.observe(
        &[ev("hit", 4, 5)],
        &far,
        origin,
        hw,
        &strings,
        &[],
        true,
        false,
    );
    assert_eq!(announcer.active().len(), before);
}

#[test]
fn cooldown_preemption_active_cap_and_fresh_ids() {
    let (en, catalog) = make_catalog();
    let strings = Strings::new(Some(&catalog), &en);
    let mut announcer = Announcer::new([
        AnnouncementSpec::from(&Announcement::polite("hit", "hit")),
        AnnouncementSpec::from(
            &Announcement::polite("free", "door")
                .cooldown_ms(0)
                .with_caption(),
        ),
        AnnouncementSpec::from(&Announcement::assertive("alert", "alert")),
    ]);
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    let hw = Fx::from_int(10);

    // Distinct (event, text, side) messages pass while identical repeat is suppressed.
    announcer.observe(
        &[ev("hit", 1, 5), ev("hit", 1, 5), ev("hit", 2, 5)],
        &EventPositions::default(),
        origin,
        hw,
        &strings,
        &[],
        true,
        false,
    );
    assert_eq!(announcer.active().len(), 2);
    let id0 = announcer.active()[0].id;
    let id1 = announcer.active()[1].id;
    assert_ne!(id0, id1);

    // Cooldown of 0 never suppresses and every accepted announcement gets a fresh ID.
    announcer.observe(
        &[ev("free", 0, 0), ev("free", 0, 0)],
        &EventPositions::default(),
        origin,
        hw,
        &strings,
        &[],
        true,
        false,
    );
    assert_eq!(announcer.active().len(), 4);
    assert_ne!(announcer.active()[2].id, announcer.active()[3].id);

    // Advance expires live entries and polite cooldowns.
    announcer.advance(Announcer::LIVE_TTL_MS);
    assert!(announcer.active().is_empty());
    announcer.observe(
        &[ev("hit", 1, 5)],
        &EventPositions::default(),
        origin,
        hw,
        &strings,
        &[],
        true,
        false,
    );
    assert_eq!(announcer.active().len(), 1);
    assert_ne!(announcer.active()[0].id, id0);

    // Clear keeps sequence monotonic so IDs never repeat.
    let last_id = announcer.active()[0].id;
    announcer.clear();
    assert!(announcer.active().is_empty());

    // Queue cap 16: 16 polite + 1 assertive -> assertive evicts oldest polite;
    // then active cap 8 keeps newest 8 (ending with assertive).
    let mut batch: Vec<Event> = (0..18).map(|i| ev("hit", i, 1)).collect();
    batch.push(ev("alert", 0, 0));
    announcer.observe(
        &batch,
        &EventPositions::default(),
        origin,
        hw,
        &strings,
        &[],
        true,
        false,
    );
    let active = announcer.active();
    assert_eq!(active.len(), Announcer::MAX_ACTIVE);
    assert_eq!(active.last().unwrap().politeness, Politeness::Assertive);
    assert_ne!(active[0].id, last_id);
    assert_eq!(active[0].text, "Unit 9 took 1 damage");
}

#[test]
fn emit_live_false_and_capture_captions_false_are_isolated() {
    let (en, catalog) = make_catalog();
    let strings = Strings::new(Some(&catalog), &en);
    let mut announcer = Announcer::new([AnnouncementSpec::from(
        &Announcement::polite("door", "door").with_caption(),
    )]);
    let origin = WorldPos::from_units(Fx::ZERO, Fx::ZERO);
    let hw = Fx::from_int(10);

    // Caption-only mode leaves active, seq, and TTS cooldowns untouched.
    announcer.observe(
        &[ev("door", 0, 0)],
        &EventPositions::default(),
        origin,
        hw,
        &strings,
        &[],
        false,
        true,
    );
    assert!(announcer.active().is_empty());
    assert_eq!(
        announcer.drain_captions(),
        vec![("Door unlocked".to_string(), None)]
    );

    // Enabling live immediately after fires with no stale cooldown, and capture_captions=false buffers nothing.
    announcer.observe(
        &[ev("door", 0, 0)],
        &EventPositions::default(),
        origin,
        hw,
        &strings,
        &[],
        true,
        false,
    );
    assert_eq!(announcer.active().len(), 1);
    assert!(announcer.drain_captions().is_empty());

    // Captions are independent of TTS cooldown when emit_live and capture_captions are both true.
    announcer.observe(
        &[ev("door", 0, 0)],
        &EventPositions::default(),
        origin,
        hw,
        &strings,
        &[],
        true,
        true,
    );
    assert_eq!(announcer.active().len(), 1);
    assert_eq!(
        announcer.drain_captions(),
        vec![("Door unlocked".to_string(), None)]
    );
}
