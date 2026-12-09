//! `ConfigError::range` checks that a config value lies in an inclusive range, giving the value back when it does and
//! naming the field and the range when it does not.

use game::ConfigError;

#[test]
fn a_value_in_range_comes_back() {
    assert_eq!(ConfigError::range("speed", 3, 1, 40).unwrap(), 3);
    assert_eq!(ConfigError::range("speed", 1, 1, 40).unwrap(), 1);
    assert_eq!(ConfigError::range("speed", 40, 1, 40).unwrap(), 40);
    assert_eq!(ConfigError::range("count", 7u32, 0, 9).unwrap(), 7);
}

#[test]
fn a_value_out_of_range_names_the_field_and_range() {
    for value in [0, 41, -5] {
        let error = ConfigError::range("guard_speed", value, 1, 40).unwrap_err();
        assert_eq!(error.to_string(), "guard_speed: must be 1 to 40");
        let ConfigError::Invalid { field, problem } = error;
        assert_eq!(
            (field.as_str(), problem.as_str()),
            ("guard_speed", "must be 1 to 40")
        );
    }
}
