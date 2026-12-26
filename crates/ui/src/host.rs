//! The UI host every drawing path shares (Fixed rules 10, 17 and 18): a runner keeps one `Host` and calls
//! `resolve` once per due tick, `advance` once per frame and `draw` once per frame; captures call
//! [`draw_settled`]. A game whose tree is empty costs nothing past building the empty tree: no layout, no
//! resolution and nothing drawn, so its inputs and pixels are exactly as before.

use crate::{
    Layout, Resolver, Strings, TextEvent, Theme, ThemeError, ThemeWatch, UiCue, UiEnv, UiPointer,
    UiTouch, UiView, UiWarning, draw, layout,
};
use fixed::Vec2Fx;
use game::widget::UiTree;
use game::{DrawList, Inputs, View};
use locale::Catalog;
use std::collections::BTreeSet;

/// One runner's UI: its theme (watched or fixed), string tables, environment, presentation and resolver.
/// Host-side only: nothing here reaches the session.
pub struct Host {
    theme: Theme,
    watch: Option<ThemeWatch>,
    catalog: Option<Catalog>,
    /// The player's settings and device; a runner updates `last_input` and the safe area as they change.
    pub env: UiEnv,
    view: UiView,
    resolver: Resolver,
    /// Warnings already returned, so each is reported once.
    reported: BTreeSet<String>,
}

impl Host {
    /// A host drawing with `theme`, for a game ticking `tick_rate` times a second.
    pub fn new(theme: Theme, catalog: Option<Catalog>, env: UiEnv, tick_rate: u32) -> Host {
        Host {
            theme,
            watch: None,
            catalog,
            env,
            view: UiView::new(),
            resolver: Resolver::with_tick_rate(tick_rate),
            reported: BTreeSet::new(),
        }
    }

    /// Draws with the watch's theme from now on, replacing it whenever [`Host::poll_theme`] finds a good edit.
    pub fn watching(mut self, watch: ThemeWatch) -> Host {
        self.watch = Some(watch);
        self
    }

    /// The theme drawing uses: the watch's last good theme, else the fixed one.
    pub fn theme(&self) -> &Theme {
        self.watch.as_ref().map_or(&self.theme, ThemeWatch::theme)
    }

    /// The presentation state drawing reads.
    pub fn view(&self) -> &UiView {
        &self.view
    }

    /// String resolver using this host's catalog and locale.
    pub fn strings(&self) -> Strings<'_> {
        Strings::of(self.catalog.as_ref(), &self.env)
    }

    /// Builds the semantic accessibility tree for `tree` with live announcements (and logs `Strings::errors()` via `on_errors`).
    pub fn a11y_tree(
        &self,
        tree: &UiTree,
        camera: &View,
        tab_focus: Option<(game::WidgetId, u16)>,
        live: &[crate::a11y::LiveEntry],
        on_errors: impl FnOnce(Vec<String>),
    ) -> crate::a11y::A11yTree {
        let strings = self.strings();
        let (laid, _) = layout(
            tree,
            self.theme(),
            &self.env,
            &strings,
            &self.view,
            Some(camera),
        );
        let built = crate::a11y::A11yTree::build(
            tree, &laid, &self.env, &strings, &self.view, tab_focus, live,
        );
        on_errors(strings.errors());
        built
    }

    /// Translates and queues a screen-reader action into the resolver queue (Fixed rule 12).
    pub fn dispatch_a11y(
        &mut self,
        tree: &UiTree,
        camera: &View,
        target: &crate::a11y::A11yNode,
        action: &crate::a11y::A11yAction,
        tab_focus: &mut Option<(game::WidgetId, u16)>,
    ) -> Option<UiCue> {
        let strings = Strings::of(self.catalog.as_ref(), &self.env);
        let theme = self.watch.as_ref().map_or(&self.theme, ThemeWatch::theme);
        let (laid, _) = layout(tree, theme, &self.env, &strings, &self.view, Some(camera));
        let translated = crate::a11y::translate_action(
            tree,
            target,
            action,
            &mut self.view,
            &laid,
            self.resolver.pending_focus(),
            tab_focus,
        );
        match translated {
            crate::a11y::TranslatedAction::None => None,
            crate::a11y::TranslatedAction::Single(a) => self.resolver.queue_a11y_action(a),
            crate::a11y::TranslatedAction::Text {
                field,
                chunks,
                clear_pending,
            } => self
                .resolver
                .queue_a11y_text(field, &chunks, clear_pending, &mut self.view),
        }
    }

    /// Whether a text field is being edited, so the runner sends Escape, Enter and Backspace to it.
    pub fn editing(&self) -> bool {
        self.view.edit().is_some()
    }

    /// Reads the watched theme file again (Fixed rule 15); `None` without a watch or a change.
    pub fn poll_theme(&mut self) -> Option<Result<(), ThemeError>> {
        self.watch.as_mut()?.poll()
    }

    /// Lays `tree` out for this host with its live view; `camera` is the game's view of the same state.
    pub fn layout(&self, tree: &UiTree, camera: &View) -> (Layout, Vec<UiWarning>) {
        let strings = Strings::of(self.catalog.as_ref(), &self.env);
        let (laid, mut warnings) = layout(
            tree,
            self.theme(),
            &self.env,
            &strings,
            &self.view,
            Some(camera),
        );
        warnings.extend(strings.warnings());
        (laid, warnings)
    }

    /// Whether a finger that lands at `at` (Q16 virtual pixels) is the widgets' and not a touch control's: it is on a
    /// widget or its touch area, or the widgets have the whole screen, with a modal up or the navigation captured.
    pub fn takes_touch(&self, tree: &UiTree, camera: &View, at: Vec2Fx) -> bool {
        self.takes_every_touch(tree)
            || !tree.is_empty() && self.layout(tree, camera).0.hit(at, true).is_some()
    }

    /// Whether a touch anywhere is the UI's: a dialog is open or a menu captures navigation.
    pub fn takes_every_touch(&self, tree: &UiTree) -> bool {
        !tree.is_empty() && (tree.captures_navigation() || tree.scope().is_some())
    }

    /// Resolves one due tick (Fixed rule 10) against the tree of the pre-tick state, filling `inputs.ui` and
    /// clearing what the UI consumed. An empty tree only keeps track of what is held ([`Resolver::idle`]). Returns the
    /// presentation cues for audio.
    #[allow(clippy::too_many_arguments)]
    pub fn resolve(
        &mut self,
        tree: &UiTree,
        camera: &View,
        pointer: UiPointer,
        touches: &[UiTouch],
        text: &[TextEvent],
        inputs: &mut Inputs,
    ) -> Vec<UiCue> {
        if tree.is_empty() {
            self.resolver.idle(&mut self.view, pointer, inputs);
            return Vec::new();
        }
        let (laid, _) = self.layout(tree, camera);
        let env = self.env.clone();
        self.resolver.resolve(
            tree,
            &laid,
            &env,
            &mut self.view,
            pointer,
            touches,
            text,
            inputs,
        )
    }

    /// The window lost focus: the queue, presses, drags, the tooltip and editing end.
    pub fn blur(&mut self) {
        self.resolver.blur(&mut self.view);
    }

    /// Moves presentation time on by one frame (Fixed rule 18).
    pub fn advance(&mut self, tree: &UiTree, dt_ms: u32) {
        if tree.is_empty() && self.view.idle() {
            return;
        }
        self.view.advance(tree, dt_ms, &self.env);
    }

    /// Appends the live UI to `out` after the game's items (Fixed rule 17) and returns the warnings not
    /// returned before.
    pub fn draw(&mut self, tree: &UiTree, camera: &View, out: &mut DrawList) -> Vec<UiWarning> {
        if tree.is_empty() && self.view.leaving.is_empty() {
            return Vec::new();
        }
        let strings = Strings::of(self.catalog.as_ref(), &self.env);
        let theme = self.watch.as_ref().map_or(&self.theme, ThemeWatch::theme);
        let (laid, mut warnings) =
            layout(tree, theme, &self.env, &strings, &self.view, Some(camera));
        draw(tree, &laid, theme, &self.env, &strings, &self.view, out);
        warnings.extend(strings.warnings());
        warnings.retain(|w| self.reported.insert(format!("{w:?}")));
        warnings
    }

    /// What a capture of the same state draws with this host's theme, strings and environment.
    pub fn draw_settled(&self, tree: &UiTree, camera: &View, out: &mut DrawList) -> Vec<UiWarning> {
        let strings = Strings::of(self.catalog.as_ref(), &self.env);
        draw_settled(tree, Some(camera), self.theme(), &self.env, &strings, out)
    }

    /// A host with this one's theme, strings and settings as they are now and nothing under way, for captures.
    pub fn for_captures(&self) -> Host {
        // Captures are settled, so the tick rate is never used.
        Host::new(
            self.theme().clone(),
            self.catalog.clone(),
            self.env.clone(),
            60,
        )
    }
}

/// Appends the UI a capture draws (Fixed rule 18): `tree` laid out with a fresh view, settled, laid out again and
/// drawn, so the result is a pure function of the state, the environment, the theme and the size. Nothing for an
/// empty tree. Returns the layout's and the strings' warnings.
pub fn draw_settled(
    tree: &UiTree,
    camera: Option<&View>,
    theme: &Theme,
    env: &UiEnv,
    strings: &Strings,
    out: &mut DrawList,
) -> Vec<UiWarning> {
    if tree.is_empty() {
        return Vec::new();
    }
    let (laid, _) = layout(tree, theme, env, strings, &UiView::new(), camera);
    let settled = UiView::new().settled(tree, &laid);
    let (laid, mut warnings) = layout(tree, theme, env, strings, &settled, camera);
    draw(tree, &laid, theme, env, strings, &settled, out);
    warnings.extend(strings.warnings());
    warnings
}

/// What `game-capture`, F9 reports and the agent's `capture` append for a state's widgets: `draw_settled` with the
/// default theme, the headless environment and no string tables (a key shows as `[missing: key]`), framed by the
/// game's `view`. The window's theme and strings are its own; a capture does not know them.
pub fn draw_capture(tree: &UiTree, view: &View, out: &mut DrawList) -> Vec<UiWarning> {
    draw_capture_on(tree, view, game::Screen::LANDSCAPE, out)
}

/// `draw_capture` laid out on the game's `screen` (`Game::SCREEN`, E5 rule 14).
pub fn draw_capture_on(
    tree: &UiTree,
    view: &View,
    screen: game::Screen,
    out: &mut DrawList,
) -> Vec<UiWarning> {
    draw_capture_in(tree, view, screen, crate::Insets::default(), out)
}

/// `draw_capture_on` as on a device that covers `safe_area` of the screen's sides.
pub fn draw_capture_in(
    tree: &UiTree,
    view: &View,
    screen: game::Screen,
    safe_area: crate::Insets,
    out: &mut DrawList,
) -> Vec<UiWarning> {
    let env = UiEnv {
        screen,
        safe_area,
        ..UiEnv::headless()
    };
    let strings = Strings::new(None, &env.locale);
    draw_settled(tree, Some(view), &Theme::default(), &env, &strings, out)
}
