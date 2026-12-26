//! The structural widget tree a game declares from its state with [`crate::Game::ui`]: ids, roles, string keys,
//! values and layout hints, never a pixel position. The simulation checks recorded UI actions against it; the
//! `ui` crate lays it out, draws it and resolves input outside the simulation.

mod builder;
mod check;
mod describe;
mod state;
mod tree;
mod values;

use crate::prelude::*;
pub use builder::{Decl, Node};
pub use check::Rejection;
pub use state::{UiEvent, ui_tick};
pub use tree::{MAX_DEPTH, MAX_WIDGETS, TreeWarning, UiState, UiTree};

use crate::a11y::A11yRole;
use crate::{SpriteId, WidgetId};
use fixed::{Fx, WorldPos};

/// What a widget is, which decides the actions it takes (Fixed rule 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Screen,
    Modal,
    Row,
    Column,
    Grid,
    Stack,
    Scroll,
    Label,
    Rich,
    Image,
    Button,
    Toggle,
    Slider,
    Progress,
    Tabs,
    List,
    Slot,
    TextField,
    Spacer,
    Element,
}

impl Role {
    /// The role's name in descriptions and theme style keys: `button`, `text_field`, ...
    pub fn name(self) -> &'static str {
        use Role::*;
        match self {
            Screen => "screen",
            Modal => "modal",
            Row => "row",
            Column => "column",
            Grid => "grid",
            Stack => "stack",
            Scroll => "scroll",
            Label => "label",
            Rich => "rich",
            Image => "image",
            Button => "button",
            Toggle => "toggle",
            Slider => "slider",
            Progress => "progress",
            Tabs => "tabs",
            List => "list",
            Slot => "slot",
            TextField => "text_field",
            Spacer => "spacer",
            Element => "element",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    #[default]
    Horizontal,
    Vertical,
}

/// One of nine points of a rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Anchor {
    #[default]
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

/// What a root panel is placed against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    Screen,
    Safe,
    World(WorldPos),
}

/// Where a root panel goes: its anchor point on the same anchor point of the frame, then `offset` virtual pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub frame: Frame,
    pub anchor: Anchor,
    pub offset: [i16; 2],
}

impl Place {
    pub fn screen(anchor: Anchor) -> Place {
        Place {
            frame: Frame::Screen,
            anchor,
            offset: [0, 0],
        }
    }
    pub fn safe(anchor: Anchor) -> Place {
        Place {
            frame: Frame::Safe,
            anchor,
            offset: [0, 0],
        }
    }
    pub fn world(at: WorldPos, anchor: Anchor) -> Place {
        Place {
            frame: Frame::World(at),
            anchor,
            offset: [0, 0],
        }
    }
    pub fn offset(self, x: i16, y: i16) -> Place {
        Place {
            offset: [x, y],
            ..self
        }
    }
}

/// A width or height rule. `Fill` weights are 1..=255; `Percent` is 1..=100 of the parent's content box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    #[default]
    Fit,
    Px(u16),
    Fill(u8),
    Percent(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
}

/// A string argument, resolved by the host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    Int(i64),
    Text(String),
    Key(&'static str),
}

/// Text the host resolves; the simulation never formats it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextRef {
    Key {
        key: &'static str,
        args: Vec<(&'static str, Arg)>,
    },
    Raw(String),
    /// Text only a host service knows, such as a price in the player's currency (HS).
    Service {
        /// Starts with the service's name, as in `store.price`.
        key: &'static str,
        id: u32,
        /// Shown where there are no services: in tests, captures and replays.
        test: String,
        /// Shown while the service does not know the text.
        meanwhile: String,
    },
}

/// A string key with no arguments.
pub fn t(key: &'static str) -> TextRef {
    TextRef::Key {
        key,
        args: Vec::new(),
    }
}

/// A string key with arguments.
pub fn t_args(key: &'static str, args: Vec<(&'static str, Arg)>) -> TextRef {
    TextRef::Key { key, args }
}

impl From<String> for TextRef {
    fn from(s: String) -> TextRef {
        TextRef::Raw(s)
    }
}

impl From<&str> for TextRef {
    fn from(s: &str) -> TextRef {
        TextRef::Raw(s.to_string())
    }
}

/// A control a prompt names: confirm, back, next tab, previous tab, or a game button bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptControl {
    Confirm,
    Back,
    NextTab,
    PrevTab,
    Button(u16),
}

/// One run of rich text: text with an optional colour role, an inline sprite, or an input prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Span {
    Text {
        text: TextRef,
        color: Option<&'static str>,
    },
    Icon {
        sprite: SpriteId,
        frame: u16,
    },
    Prompt(PromptControl),
}

/// What a slot holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotContent {
    pub sprite: SpriteId,
    pub frame: u16,
    pub count: u16,
    pub tags: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SliderRange {
    pub min: Fx,
    pub max: Fx,
    pub step: Fx,
}

/// One declared widget, as the simulation, the host and tools see it.
#[derive(Clone, Debug, PartialEq)]
pub struct Widget {
    pub id: Option<WidgetId>,
    pub key: &'static str,
    pub role: Role,
    pub parent: Option<usize>,
    pub label: Option<TextRef>,
    pub tooltip: Option<TextRef>,
    pub spans: Vec<Span>,
    pub enabled: bool,
    /// Toggle 0 or 1, slider raw `Fx`, tabs index, progress raw `Fx` in `0..=65536`.
    pub value: i32,
    pub range: Option<SliderRange>,
    pub tabs: u16,
    pub slot: Option<SlotContent>,
    pub accepts: u32,
    pub alternate: bool,
    pub max_bytes: u8,
    pub text: Option<String>,
    pub selected: bool,
    pub order: Option<u16>,
    /// Navigation overrides by [`crate::UiDir`]: up, down, left, right.
    pub nav: [Option<WidgetId>; 4],
    pub wrap: bool,
    pub place: Option<Place>,
    pub axis: Axis,
    pub columns: u16,
    pub width: Size,
    pub height: Size,
    pub min: [u16; 2],
    pub max: [u16; 2],
    /// Top, right, bottom, left.
    pub padding: [u16; 4],
    pub gap: u16,
    pub justify: Justify,
    pub align: Anchor,
    pub class: Option<&'static str>,
    /// 0 for no limit.
    pub max_lines: u8,
    pub image: Option<(SpriteId, u16)>,
    /// Accessibility overrides (never printed in `UiTree::describe`, never hashed).
    pub a11y_name: Option<TextRef>,
    pub a11y_value: Option<TextRef>,
    pub a11y_description: Option<TextRef>,
    pub a11y_role: Option<A11yRole>,
    pub expanded: Option<bool>,
    pub a11y_hidden: bool,
}

impl Widget {
    /// A widget of `role` with every other field at its default: enabled, fit sizes, no limits.
    pub fn new(role: Role) -> Widget {
        Widget {
            id: None,
            key: "",
            role,
            parent: None,
            label: None,
            tooltip: None,
            spans: Vec::new(),
            enabled: true,
            value: 0,
            range: None,
            tabs: 0,
            slot: None,
            accepts: 0,
            alternate: false,
            max_bytes: 0,
            text: None,
            selected: false,
            order: None,
            nav: [None; 4],
            wrap: false,
            place: None,
            axis: Axis::Horizontal,
            columns: 0,
            width: Size::Fit,
            height: Size::Fit,
            min: [0, 0],
            max: [u16::MAX, u16::MAX],
            padding: [0; 4],
            gap: 0,
            justify: Justify::Start,
            align: Anchor::TopLeft,
            class: None,
            max_lines: 0,
            image: None,
            a11y_name: None,
            a11y_value: None,
            a11y_description: None,
            a11y_role: None,
            expanded: None,
            a11y_hidden: false,
        }
    }
}
