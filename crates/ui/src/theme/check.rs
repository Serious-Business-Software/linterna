//! Theme validation (Fixed rule 15): colours parse, every colour name and sprite name resolves, text sizes are
//! positive, and every text, ring and edge colour pair both contrasts use meets the WCAG ratio.

use super::file::{Section, ThemeFile};
use super::{Theme, ThemeError, WidgetState, locate::locate, parse_hex};
use crate::env::Contrast;
use game::Rgba;

const STATES: [&str; 7] = [
    "normal", "hovered", "focused", "pressed", "disabled", "selected", "checked",
];

/// The cues a theme's cue table may name.
const CUES: [&str; 4] = ["hover", "drag_start", "drop_rejected", "scroll"];

/// Text needs 4.5 to 1 against its fill; the focus ring and control edges need 3 to 1 against the background.
pub const TEXT_RATIO: f64 = 4.5;
pub const EDGE_RATIO: f64 = 3.0;

pub(super) fn validate(
    theme: &Theme,
    raw: &ThemeFile,
    file: &str,
    json: &str,
) -> Result<(), ThemeError> {
    let fail = |pointer: String, message: String| {
        let (line, column) = locate(json, &pointer);
        let file = file.to_string();
        ThemeError {
            file,
            pointer,
            line,
            column,
            message,
        }
    };
    if let Some(name) = raw.cues.keys().find(|k| !CUES.contains(&k.as_str())) {
        let expected = CUES.join(", ");
        let message = format!("unknown cue `{name}`; expected one of {expected}");
        return Err(fail(format!("/cues/{name}"), message));
    }
    let high = raw.high_contrast.clone().unwrap_or_default();
    for (contrast, base, section) in [
        (Contrast::Normal, "", raw.section()),
        (Contrast::High, "/high_contrast", high.clone()),
    ] {
        references(theme, contrast, &section).map_err(|(p, m)| fail(format!("{base}{p}"), m))?;
    }
    for contrast in [Contrast::Normal, Contrast::High] {
        let base = if contrast == Contrast::High && raw.high_contrast.is_some() {
            "/high_contrast"
        } else {
            ""
        };
        contrast_pairs(theme, contrast, &high, base).map_err(|(p, m)| fail(p, m))?;
    }
    Ok(())
}

/// Colours, colour and sprite names and text sizes in one section as written.
fn references(theme: &Theme, contrast: Contrast, s: &Section) -> Result<(), (String, String)> {
    for (name, value) in &s.colors {
        if value.strip_prefix('#').and_then(parse_hex).is_none() {
            let msg = format!("{value:?} is not a colour: write #rrggbb or #rrggbbaa");
            return Err((format!("/colors/{name}"), msg));
        }
    }
    for (name, &px) in &s.text {
        if px == 0 {
            return Err((
                format!("/text/{name}"),
                "a text size must be at least 1".into(),
            ));
        }
    }
    if let Some(focus) = &s.focus {
        theme
            .color(focus, contrast)
            .ok_or(("/focus".to_string(), unknown_color(focus)))?;
    }
    for (key, set) in &s.styles {
        for (i, state) in STATES.iter().enumerate() {
            let Some(style) = set.state(i) else { continue };
            let at = |field: &str| format!("/styles/{key}/{state}/{field}");
            for (field, name) in [
                ("fill", &style.fill),
                ("border", &style.border),
                ("text", &style.text),
            ] {
                if let Some(n) = name
                    .as_deref()
                    .filter(|n| theme.color(n, contrast).is_none())
                {
                    return Err((at(field), unknown_color(n)));
                }
            }
            if let (Some(atlas), Some(name)) = (theme.atlas, &style.sprite)
                && atlas.sprite(name).is_none()
            {
                let message = format!("no sprite called {name:?} in the atlas");
                return Err((at("sprite"), message));
            }
        }
    }
    Ok(())
}

fn unknown_color(name: &str) -> String {
    format!("no colour called {name:?}: name one under \"colors\" or write #rrggbb")
}

/// Every role and class combination the styles name, in every state, checked for contrast.
fn contrast_pairs(
    theme: &Theme,
    c: Contrast,
    high: &Section,
    base: &str,
) -> Result<(), (String, String)> {
    let section = &theme.sections[usize::from(c == Contrast::High)];
    let background = theme
        .color("background", c)
        .unwrap_or(Rgba::new(0, 0, 0, 255));
    let focus = theme.focus_color(c);
    if ratio(focus, background) < EDGE_RATIO {
        return Err((
            format!("{base}/focus"),
            low("the focus ring", focus, background, EDGE_RATIO),
        ));
    }
    let keys: Vec<&String> = section.styles.keys().collect();
    let roles = keys.iter().filter(|k| !k.contains('.'));
    let classes: Vec<Option<&str>> = std::iter::once(None)
        .chain(
            keys.iter()
                .filter_map(|k| k.split_once('.').map(|(_, c)| Some(c))),
        )
        .collect();
    for role in roles {
        for &class in &classes {
            for (i, state) in WidgetState::ALL.into_iter().enumerate() {
                let style = theme.style_for(role, class, state, c);
                let fill = style.fill.map_or(background, |f| over(f, background));
                let named = [
                    class.map(|k| format!("{role}.{k}")),
                    class.map(|k| format!(".{k}")),
                ];
                let key = named
                    .into_iter()
                    .flatten()
                    .find(|k| section.styles.contains_key(k));
                let key = key.unwrap_or_else(|| role.to_string());
                let declared =
                    |k: &str| section.styles.get(k).is_some_and(|s| s.state(i).is_some());
                let state_name = if declared(&key) { STATES[i] } else { "normal" };
                let in_high = c == Contrast::High && high.styles.contains_key(&key);
                let prefix = if in_high { base } else { "" };
                let at = format!("{prefix}/styles/{key}/{state_name}");
                if ratio(style.text, fill) < TEXT_RATIO {
                    return Err((at, low("text", style.text, fill, TEXT_RATIO)));
                }
                if let Some(edge) = style.border.filter(|_| style.border_width > 0)
                    && ratio(edge, background) < EDGE_RATIO
                {
                    return Err((at, low("the edge", edge, background, EDGE_RATIO)));
                }
            }
        }
    }
    Ok(())
}

fn low(what: &str, a: Rgba, b: Rgba, need: f64) -> String {
    let r = ratio(a, b);
    format!(
        "contrast of {what} {} on {} is {r:.2} to 1, below {need} to 1",
        hex(a),
        hex(b)
    )
}

fn hex(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// `top` drawn over the opaque `under`, straight alpha.
fn over(top: Rgba, under: Rgba) -> Rgba {
    let a = u32::from(top.a);
    let mix = |t: u8, u: u8| ((u32::from(t) * a + u32::from(u) * (255 - a) + 127) / 255) as u8;
    Rgba::new(
        mix(top.r, under.r),
        mix(top.g, under.g),
        mix(top.b, under.b),
        255,
    )
}

/// The WCAG 2 relative luminance of an sRGB colour, ignoring alpha.
pub fn luminance(c: Rgba) -> f64 {
    let lin = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// The WCAG contrast ratio of two colours, from 1 to 21.
pub fn ratio(a: Rgba, b: Rgba) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
