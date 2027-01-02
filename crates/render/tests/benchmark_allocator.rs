#[test]
fn renderer_examples_use_the_default_allocator() {
    // Renderer timings should measure the same allocator as a normal application.
    // Counting heap calls belongs in a separate instrumented executable.
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    for entry in std::fs::read_dir(examples).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(
                !text.contains("#[global_allocator]"),
                "{} overrides the application allocator",
                path.display()
            );
        }
    }
}
