use game::launch::{Capabilities, LaunchContext, LocalDate, Microphone};

fn date(y: u16, m: u8, d: u8) -> LocalDate {
    LocalDate::new(y, m, d).unwrap()
}

#[test]
fn dates_exist_only_when_the_day_does() {
    assert!(LocalDate::new(2024, 2, 29).is_some());
    assert!(LocalDate::new(2026, 2, 29).is_none());
    assert!(LocalDate::new(2000, 2, 29).is_some());
    assert!(LocalDate::new(1900, 2, 29).is_none());
    assert!(LocalDate::new(2026, 4, 31).is_none());
    assert!(LocalDate::new(2026, 13, 1).is_none());
    assert!(LocalDate::new(2026, 0, 1).is_none());
    assert!(LocalDate::new(2026, 1, 0).is_none());
    assert!(LocalDate::new(0, 1, 1).is_none());
    assert!(LocalDate::new(10_000, 1, 1).is_none());
    assert_eq!(date(2026, 12, 12).yyyymmdd(), 20_261_212);
    assert!(date(2026, 12, 31) < date(2027, 1, 1));
}

#[test]
fn unix_times_become_local_dates() {
    assert_eq!(LocalDate::from_unix(0, 0), Some(date(1970, 1, 1)));
    assert_eq!(LocalDate::from_unix(-1, 0), Some(date(1969, 12, 31)));
    // 2024-02-29 12:00 UTC.
    let leap_noon = 1_709_208_000;
    assert_eq!(LocalDate::from_unix(leap_noon, 0), Some(date(2024, 2, 29)));
    assert_eq!(
        LocalDate::from_unix(leap_noon, 14 * 3600),
        Some(date(2024, 3, 1))
    );
    assert_eq!(
        LocalDate::from_unix(leap_noon, -12 * 3600),
        Some(date(2024, 2, 29))
    );
    assert_eq!(
        LocalDate::from_unix(leap_noon, -12 * 3600 - 1),
        Some(date(2024, 2, 28))
    );
    // 2026-12-31 23:30 UTC is already 2027 in Paris and still 2026 in New York.
    let new_year = 1_798_759_800;
    assert_eq!(LocalDate::from_unix(new_year, 3600), Some(date(2027, 1, 1)));
    assert_eq!(
        LocalDate::from_unix(new_year, -5 * 3600),
        Some(date(2026, 12, 31))
    );
    assert_eq!(LocalDate::from_unix(0, 18 * 3600 + 1), None);
    assert_eq!(LocalDate::from_unix(0, -18 * 3600 - 1), None);
    assert_eq!(LocalDate::from_unix(i64::MAX, 3600), None);
    assert_eq!(LocalDate::from_unix(-62_135_596_801, 0), None);
    assert_eq!(
        LocalDate::from_unix(-62_135_596_800, 0),
        Some(date(1, 1, 1))
    );
}

#[test]
fn every_day_from_1970_to_2100_follows_the_previous_one() {
    let mut previous = date(1969, 12, 31);
    for day in 0..47_847_i64 {
        let next = LocalDate::from_unix(day * 86_400 + 43_200, 0).unwrap();
        assert!(next > previous, "{next:?} after {previous:?}");
        let same_month = next.year() == previous.year() && next.month() == previous.month();
        if same_month {
            assert_eq!(next.day(), previous.day() + 1);
        } else {
            assert_eq!(next.day(), 1, "{next:?}");
        }
        previous = next;
    }
    assert_eq!(previous, date(2100, 12, 31));
}

#[test]
fn contexts_round_trip_and_refuse_what_they_do_not_know() {
    let context = LaunchContext {
        date: Some(date(2026, 12, 12)),
        capabilities: Capabilities {
            motion: true,
            haptic_patterns: false,
            microphone: Microphone::Denied,
        },
        entry: 3,
        profile: Some(serde_json::json!({"best": 12, "seen": [1, 2]})),
        saves: Vec::new(),
    };
    let json = serde_json::to_value(&context).unwrap();
    assert_eq!(
        json["date"],
        serde_json::json!({"year": 2026, "month": 12, "day": 12})
    );
    let back: LaunchContext = serde_json::from_value(json).unwrap();
    assert_eq!(back, context);
    let defaults: LaunchContext = serde_json::from_str("{}").unwrap();
    assert_eq!(defaults, LaunchContext::default());
    assert_eq!(defaults.capabilities, Capabilities::none());
    assert!(!defaults.capabilities.microphone_usable());
    let unknown = serde_json::from_str::<LaunchContext>(r#"{"weather": 1}"#);
    assert!(unknown.is_err());
    let unknown_cap = serde_json::from_str::<LaunchContext>(r#"{"capabilities": {"gps": true}}"#);
    assert!(unknown_cap.is_err());
    let bad_date =
        serde_json::from_str::<LaunchContext>(r#"{"date": {"year": 2026, "month": 2, "day": 30}}"#);
    assert!(bad_date.unwrap_err().to_string().contains("2026-02-30"));
}

#[test]
fn profiles_read_as_the_game_s_type() {
    #[derive(serde::Deserialize, Debug, PartialEq)]
    struct Profile {
        best: u32,
    }
    let mut context = LaunchContext::default();
    assert_eq!(context.profile_as::<Profile>(), Ok(None));
    context.profile = Some(serde_json::json!({"best": 9}));
    assert_eq!(
        context.profile_as::<Profile>(),
        Ok(Some(Profile { best: 9 }))
    );
    context.profile = Some(serde_json::json!({"best": "nine"}));
    assert!(context.profile_as::<Profile>().is_err());
}
