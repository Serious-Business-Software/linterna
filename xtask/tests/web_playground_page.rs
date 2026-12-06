use xtask::web::playground_page;

#[test]
fn the_playground_page_has_the_canvas_six_scenes_and_the_restart_slider() {
    let html = playground_page();
    for needle in [
        "<canvas id=\"game\"",
        "start(\"game\", \"playground\", 1, [])",
        "restart(sets(value))",
        "data-scene=\"drop\"",
        "data-scene=\"bounce\"",
        "data-scene=\"slide\"",
        "data-scene=\"stack\"",
        "data-scene=\"bullet\"",
        "data-scene=\"walker\"",
        "id=\"slider\"",
        "gravity",
        "bounciness",
        "friction",
        "ball_speed",
        "step_height",
        "WebGPU or WebGL2",
        "./linterna_web.js",
    ] {
        assert!(html.contains(needle), "the page lacks {needle:?}");
    }
}
