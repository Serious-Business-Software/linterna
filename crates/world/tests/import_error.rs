use fixed::Fx;
use world::import::{ImportError, PropertyValue};

#[test]
fn import_errors_keep_the_context_and_the_message() {
    let error = ImportError::new("layer \"Ground\"", "missing width");
    assert_eq!(error.context(), "layer \"Ground\"");
    assert_eq!(error.message(), "missing width");
    assert_eq!(error.to_string(), "layer \"Ground\": missing width");
    let boxed: Box<dyn std::error::Error> = Box::new(error.clone());
    assert_eq!(boxed.to_string(), "layer \"Ground\": missing width");
}

#[test]
fn property_values_keep_every_kind_and_raw_fixed_floats() {
    let values = [
        PropertyValue::Bool(true),
        PropertyValue::Int(-2),
        PropertyValue::Float(Fx::parse("1.5").unwrap()),
        PropertyValue::String("name".into()),
        PropertyValue::Color("#ff0000".into()),
        PropertyValue::File("tiles.png".into()),
        PropertyValue::Object(7),
        PropertyValue::Class("Actor".into()),
    ];
    assert_eq!(values.len(), 8);
    let json = serde_json::to_value(&values[2]).unwrap();
    assert_eq!(json, serde_json::json!({"Float": 98_304}));
    let back: PropertyValue = serde_json::from_value(json).unwrap();
    assert_eq!(back, values[2]);
}
