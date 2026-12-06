use app::sim_thread::batch_inputs;
use sim::load_scenario;

#[test]
fn a_batch_feeds_the_scripted_inputs_of_its_ticks() {
    let s = load_scenario(include_str!("data/minimal.json")).unwrap();
    for start in [0u32, 7, 59] {
        let want: Vec<_> = (start..start + 5).map(|t| s.input_at(t)).collect();
        assert_eq!(batch_inputs(&s, None, start, 5), want);
    }
    assert!(batch_inputs(&s, None, 3, 0).is_empty());
}

#[test]
fn held_keys_feed_every_tick_of_a_batch() {
    let s = load_scenario(include_str!("data/minimal.json")).unwrap();
    assert_eq!(
        batch_inputs(&s, Some([1, -1]), 10, 2),
        vec![[1, -1], [1, -1]]
    );
}
