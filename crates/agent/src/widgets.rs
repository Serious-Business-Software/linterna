//! The agent's widget query and UI sugar (UI contract, agent JSON). A session is laid out as a headless host lays
//! it out: the default theme, no string tables, a fresh view and the game's camera, for `UiEnv::headless()` or the
//! environment the `ui` command names. Nothing here enters the simulation: `navigate` only picks the recorded
//! action a key press would have.

use crate::command::{UiContrast, UiEnvArgs, UiInputKind};
use crate::{AgentError, DynSession, ErrorCode, Response};
use game::platform::InputKind;
use game::widget::Rejection;
use game::{UiAction, UiDir};
use ui::{Contrast, Insets, Layout, Resolver, Strings, TextScale, Theme, UiEnv, UiView, UiWarning};

fn bad(message: String) -> AgentError {
    AgentError {
        code: ErrorCode::BadInputs,
        message,
        valid: Vec::new(),
    }
}

/// The host environment `args` describes, from `UiEnv::headless()`.
fn env(args: Option<&UiEnvArgs>) -> Result<UiEnv, AgentError> {
    let mut env = UiEnv::headless();
    let Some(args) = args else {
        return Ok(env);
    };
    if let Some(percent) = args.text_scale {
        env.text_scale = match percent {
            100 => TextScale::P100,
            125 => TextScale::P125,
            150 => TextScale::P150,
            200 => TextScale::P200,
            other => {
                let valid = ["100", "125", "150", "200"].map(String::from).to_vec();
                let message = format!("text_scale {other} is not a text size");
                return Err(AgentError {
                    valid,
                    ..bad(message)
                });
            }
        };
    }
    if let Some(contrast) = args.contrast {
        env.contrast = match contrast {
            UiContrast::Normal => Contrast::Normal,
            UiContrast::High => Contrast::High,
        };
    }
    if let Some(tag) = &args.locale {
        env.locale = locale::Locale::parse(tag)
            .map_err(|e| bad(format!("locale {tag:?} is not a locale tag: {e}")))?;
    }
    if let Some([top, right, bottom, left]) = args.safe_area {
        env.safe_area = Insets {
            top,
            right,
            bottom,
            left,
        };
    }
    if let Some(kind) = args.last_input {
        env.last_input = match kind {
            UiInputKind::KeyboardMouse => InputKind::KeyboardMouse,
            UiInputKind::Touch => InputKind::Touch,
            UiInputKind::Controller => InputKind::Controller,
        };
    }
    Ok(env)
}

/// The session's widgets laid out for `env`, with the layout's and the strings' warnings.
fn laid_out(s: &dyn DynSession, env: &UiEnv) -> (game::UiTree, Layout, Vec<UiWarning>) {
    let tree = s.ui_tree();
    let strings = Strings::new(None, &env.locale);
    let theme = Theme::default();
    let (layout, mut warnings) = ui::layout(
        &tree,
        &theme,
        env,
        &strings,
        &UiView::new(),
        Some(&s.view()),
    );
    warnings.extend(strings.warnings());
    (tree, layout, warnings)
}

/// The answer to the `ui` command.
pub(crate) fn describe(
    s: &dyn DynSession,
    args: Option<&UiEnvArgs>,
) -> Result<Response, AgentError> {
    let env = UiEnv {
        screen: s.screen(),
        ..env(args)?
    };
    let (tree, layout, warnings) = laid_out(s, &env);
    let strings = Strings::new(None, &env.locale);
    Ok(Response::Ui {
        tick: s.tick(),
        widgets: ui::describe_ui(&tree, &layout, &strings),
        warnings: warnings.iter().map(|w| format!("{w:?}")).collect(),
    })
}

/// The action a press of `dir` records from the session's current focus, as the headless layout places it.
pub(crate) fn navigate(s: &dyn DynSession, dir: UiDir) -> Option<UiAction> {
    let env = UiEnv {
        screen: s.screen(),
        ..UiEnv::headless()
    };
    let (tree, layout, _) = laid_out(s, &env);
    Resolver::navigate(&tree, &layout, dir)
}

/// The rejection as the `ui_rejected` reason spells it.
pub(crate) fn reason(r: Rejection) -> String {
    let mut out = String::new();
    for (i, c) in format!("{r:?}").chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}
