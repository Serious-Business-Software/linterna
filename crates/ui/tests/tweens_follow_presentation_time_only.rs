//! Conformance test 35 of the UI toolkit contract (Fixed rule 18): tweens run on presentation time only. The five
//! easings give fixed values at fixed times; `UiView::advance` starts an appear tween for each widget that enters
//! the tree (once, for the outermost) and a disappear tween for each root that leaves it, drawn from the tree the
//! resolver last saw; reduce motion ends every tween at once; once they end the UI draws exactly as with a fresh
//! view; and none of it changes a hash or an event.

mod support;

use game::session::Session;
use game::{DrawList, Game, Inputs, UiAction, UiTree};
use support::*;
use ui::{
    APPEAR, DISAPPEAR, Ease, Resolver, Strings, Theme, Tween, UiEnv, UiPointer, UiView, draw,
    layout,
};

fn tween(duration_ms: u16, ease: Ease) -> Tween {
    Tween { duration_ms, ease }
}

#[test]
fn easings_give_fixed_values_at_fixed_times() {
    let linear = tween(100, Ease::Linear);
    assert_eq!(
        [0, 25, 50, 100, 500].map(|t| linear.at(t)),
        [0.0, 0.25, 0.5, 1.0, 1.0]
    );
    assert_eq!(
        [0, 50, 100].map(|t| tween(100, Ease::In).at(t)),
        [0.0, 0.25, 1.0]
    );
    assert_eq!(
        [0, 50, 100].map(|t| tween(100, Ease::Out).at(t)),
        [0.0, 0.75, 1.0]
    );
    let in_out = tween(100, Ease::InOut);
    assert_eq!(
        [0, 25, 50, 75, 100].map(|t| in_out.at(t)),
        [0.0, 0.125, 0.5, 0.875, 1.0]
    );
    let back = tween(100, Ease::BackOut);
    assert_eq!((back.at(0), back.at(100)), (0.0, 1.0));
    let peak = back.at(50);
    assert!(
        peak > 1.08 && peak < 1.09,
        "back-out passes its end: {peak}"
    );
    assert_eq!(tween(0, Ease::In).at(0), 1.0, "no duration is already done");
    assert_eq!((APPEAR.ease, DISAPPEAR.ease), (Ease::Out, Ease::In));
    assert_eq!(
        (APPEAR.at(0), DISAPPEAR.at(0)),
        (0.0, 0.0),
        "both take time"
    );
}

struct Host {
    session: Session<Showcase>,
    resolver: Resolver,
    view: UiView,
    env: UiEnv,
}

impl Host {
    fn new(env: UiEnv) -> Host {
        Host {
            session: new_session(),
            resolver: Resolver::new(),
            view: UiView::new(),
            env,
        }
    }

    fn tree(&self) -> UiTree {
        UiTree::of::<Showcase>(self.session.state())
    }

    /// One frame of `ms` presentation time.
    fn frame(&mut self, ms: u32) {
        let tree = self.tree();
        self.view.advance(&tree, ms, &self.env);
    }

    /// One tick through the resolver with `action`.
    fn tick(&mut self, action: Option<UiAction>) {
        let tree = self.tree();
        let strings = Strings::new(None, &self.env.locale);
        let camera = Showcase::view(self.session.state());
        let theme = Theme::default();
        let (out, _) = layout(
            &tree,
            &theme,
            &self.env,
            &strings,
            &self.view,
            Some(&camera),
        );
        let mut inputs = Inputs {
            ui: action,
            ..Inputs::default()
        };
        let (env, view) = (&self.env, &mut self.view);
        let none = UiPointer::default();
        self.resolver
            .resolve(&tree, &out, env, view, none, &[], &[], &mut inputs);
        self.session.step(&inputs);
    }

    fn drawn(&self, view: &UiView) -> String {
        let tree = self.tree();
        let strings = Strings::new(None, &self.env.locale);
        let camera = Showcase::view(self.session.state());
        let theme = Theme::default();
        let (out, _) = layout(&tree, &theme, &self.env, &strings, view, Some(&camera));
        let mut list = DrawList::default();
        draw(&tree, &out, &theme, &self.env, &strings, view, &mut list);
        format!("{list:?}")
    }
}

#[test]
fn widgets_appear_and_disappear_on_tree_changes() {
    let mut host = Host::new(UiEnv::headless());
    host.frame(16);
    assert_eq!(
        host.view.appearing(TITLE),
        Some(0.0),
        "the first frame shows the title arriving"
    );
    assert_eq!(
        host.view.appearing(PLAY),
        None,
        "only the outermost new widget tweens"
    );
    let fresh = host.drawn(&UiView::new());
    assert_ne!(host.drawn(&host.view), fresh);
    host.frame(80);
    assert_eq!(host.view.appearing(TITLE), Some(APPEAR.at(80)));
    host.frame(u32::from(APPEAR.duration_ms));
    assert_eq!(host.view.appearing(TITLE), None);
    assert_eq!(
        host.drawn(&host.view),
        fresh,
        "settled, it draws as a fresh view does"
    );

    host.tick(Some(UiAction::Activate(SETTINGS)));
    host.tick(None);
    host.frame(16);
    assert_eq!(host.view.appearing(SETTINGS_SCREEN), Some(0.0));
    assert_eq!(host.view.disappearing(), vec![(TITLE, 0.0)]);
    let both = host.drawn(&host.view);
    assert!(
        both.contains("title.name"),
        "the title still draws while it leaves"
    );
    assert!(!host.drawn(&UiView::new()).contains("title.name"));
    host.frame(60);
    assert_eq!(host.view.disappearing(), vec![(TITLE, DISAPPEAR.at(60))]);
    host.frame(1000);
    assert_eq!(host.view.disappearing(), vec![]);
    assert_eq!(host.view.appearing(SETTINGS_SCREEN), None);
    assert_eq!(host.drawn(&host.view), host.drawn(&UiView::new()));

    // A widget that enters an open screen tweens on its own: the confirm dialog over the title.
    host.tick(Some(UiAction::Activate(SETTINGS_BACK)));
    host.tick(Some(UiAction::Activate(QUIT)));
    host.tick(None);
    host.frame(16);
    assert_eq!(host.view.appearing(CONFIRM), Some(0.0));
    assert_eq!(host.view.appearing(YES), None);
}

#[test]
fn reduce_motion_ends_every_tween_at_once() {
    let calm = UiEnv {
        reduce_motion: true,
        ..UiEnv::headless()
    };
    let mut host = Host::new(calm.clone());
    host.frame(16);
    assert_eq!(host.view.appearing(TITLE), None);
    host.tick(Some(UiAction::Activate(SETTINGS)));
    host.tick(None);
    host.frame(16);
    assert_eq!(host.view.appearing(SETTINGS_SCREEN), None);
    assert_eq!(host.view.disappearing(), vec![]);
    assert_eq!(host.drawn(&host.view), host.drawn(&UiView::new()));

    // Turned on mid-tween, it ends the tweens already running.
    let mut host = Host::new(UiEnv::headless());
    host.frame(16);
    host.tick(Some(UiAction::Activate(SETTINGS)));
    host.tick(None);
    host.frame(16);
    assert!(host.view.appearing(SETTINGS_SCREEN).is_some());
    assert_eq!(host.view.disappearing().len(), 1);
    host.env = calm;
    host.frame(0);
    assert_eq!(host.view.appearing(SETTINGS_SCREEN), None);
    assert_eq!(host.view.disappearing(), vec![]);
}

#[test]
fn presentation_time_never_reaches_the_hash() {
    let script = [
        Some(UiAction::Activate(SETTINGS)),
        None,
        Some(UiAction::Set(TABS, 2)),
        None,
        Some(UiAction::Activate(SETTINGS_BACK)),
        Some(UiAction::Activate(QUIT)),
        Some(UiAction::Activate(NO)),
        None,
    ];
    let run = |env: Option<UiEnv>, ms: u32| {
        let mut host = Host::new(env.clone().unwrap_or_else(UiEnv::headless));
        let mut seen = Vec::new();
        for action in script {
            match env {
                Some(_) => {
                    host.frame(ms);
                    host.tick(action);
                    host.frame(ms);
                }
                None => {
                    host.session.step(&Inputs {
                        ui: action,
                        ..Inputs::default()
                    });
                }
            }
            seen.push((host.session.hash(), host.session.events().to_vec()));
        }
        seen
    };
    let plain = run(None, 0);
    let calm = UiEnv {
        reduce_motion: true,
        ..UiEnv::headless()
    };
    for (env, ms) in [(UiEnv::headless(), 1), (UiEnv::headless(), 70), (calm, 16)] {
        assert_eq!(run(Some(env), ms), plain);
    }
}
