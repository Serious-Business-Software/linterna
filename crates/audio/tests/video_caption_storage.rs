use audio::captions::Captions;

#[test]
fn caption_replacement_reuses_storage() {
    let mut c = Captions::default();
    c.set_video(&["a long line with room to spare".to_owned()]);
    let space = c.shown()[0].text.capacity();
    c.set_video(&["short".to_owned()]);
    assert!(c.shown()[0].text.capacity() >= space);
}

#[test]
fn overflow_preserves_first_occurrences_and_sound_order() {
    for n in 0..=48 {
        let mut c = Captions::default();
        c.push_line("effect".into(), None);
        c.advance(99);
        let input: Vec<_> = (0..n)
            .map(|i| {
                if i % 5 == 0 {
                    String::new()
                } else {
                    format!("cue {}", i % 11)
                }
            })
            .collect();
        let mut expected = vec!["effect".to_owned()];
        for line in &input {
            if !line.is_empty() && !expected.contains(line) {
                expected.push(line.clone());
            }
        }
        c.set_video(&input);
        assert_eq!(c.lines(), expected[expected.len().saturating_sub(3)..]);
        if expected.len() <= 3 {
            assert_eq!(c.shown()[0].left_ns, audio::captions::CAPTION_NS - 99);
        }
        c.set_video(&[]);
        assert_eq!(c.shown().len(), usize::from(expected.len() <= 3));
    }
}
