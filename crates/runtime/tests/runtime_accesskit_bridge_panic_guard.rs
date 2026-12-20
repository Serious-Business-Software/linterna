#![cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]

use game::UiTree;
use runtime::a11y::Bridge;
use ui::a11y::A11yTree;
use ui::{Strings, Theme, UiEnv, UiView, layout};

fn base_tree() -> A11yTree {
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let view = UiView::new();
    let ui_tree = UiTree::default();
    let (laid, _) = layout(&ui_tree, &Theme::default(), &env, &strings, &view, None);
    A11yTree::build(&ui_tree, &laid, &env, &strings, &view, None, &[])
}

#[test]
fn inactive_skips_builder_and_panic_disables_and_logs_once() {
    let mut bridge = Bridge::new();
    let mut built = false;
    bridge.update_if_active(|| {
        built = true;
        (base_tree(), ([0.0, 0.0], [1.0, 1.0]))
    });
    assert!(!built);
    assert!(!bridge.is_active());
    assert!(!bridge.is_disabled());

    let mut logs = Vec::new();
    let r1 = bridge.run_guarded_with("init", || -> i32 { panic!("no bus") }, |m| logs.push(m));
    assert_eq!(r1, None);
    assert!(bridge.is_disabled());
    assert_eq!(logs.len(), 1);
    assert!(logs[0].contains("no bus"), "{}", logs[0]);

    // Repeated failure stays disabled and never logs a second time.
    let r2 = bridge.run_guarded_with("retry", || -> i32 { panic!("again") }, |m| logs.push(m));
    assert_eq!(r2, None);
    assert_eq!(logs.len(), 1);

    // detach_window resets disabled for Android resume while keeping logged_once.
    bridge.detach_window();
    assert!(!bridge.is_disabled());
    assert!(!bridge.is_active());
    let r3 = bridge.run_guarded_with(
        "resume",
        || -> i32 { panic!("still gone") },
        |m| logs.push(m),
    );
    assert_eq!(r3, None);
    assert!(bridge.is_disabled());
    assert_eq!(logs.len(), 1);

    let off = Bridge::new_disabled();
    assert!(off.is_disabled());
    assert!(!off.is_active());
}
