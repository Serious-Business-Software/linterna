use game::Inputs;

#[test]
fn optional_aim_preserves_the_legacy_input_shape() {
    let legacy = concat!(
        r#"{"players":[{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0},"#,
        r#"{"axis":[0,0],"buttons":0},{"axis":[0,0],"buttons":0}]}"#
    );
    let mut input: Inputs = serde_json::from_str(legacy).unwrap();
    assert_eq!(input.aim(1), None);
    assert_eq!(serde_json::to_string(&input).unwrap(), legacy);

    input.aim[1] = Some([32767, -32767]);
    assert_eq!(input.clamped().aim(1), Some([32767, -32767]));
    assert_eq!(input.aim(4), None);
    let encoded = serde_json::to_string(&input).unwrap();
    assert!(encoded.ends_with(r#""aim":[null,[32767,-32767],null,null]}"#));
    assert_eq!(serde_json::from_str::<Inputs>(&encoded).unwrap(), input);
    assert!(serde_json::from_str::<Inputs>(r#"{"players":[{}],"aim":[[1,2]]}"#).is_err());
    assert!(serde_json::from_str::<Inputs>(r#"{"players":[{"axs":[1,0]}]}"#).is_err());
}
