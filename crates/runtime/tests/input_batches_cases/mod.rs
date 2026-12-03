use crate::input_fixture::Fixture;
use game::Inputs;
use runtime::input::InputBackend;

fn golden(name: &str) -> Vec<Inputs> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/input-contract")
        .join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

pub fn assert_ordered_batches(input: &mut Fixture, source: &mut dyn InputBackend) {
    let actual: Vec<_> = (0..3).flat_map(|_| input.frame(source, 1)).collect();
    assert_eq!(actual, golden("same-batches.json"));
}
