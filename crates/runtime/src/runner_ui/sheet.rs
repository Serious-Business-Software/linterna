//! A service's sheet (`services::Sheet`) as widgets over the game (HS).

use game::widget::{Anchor, Place, Size};
use game::{Inputs, UiState, UiTree, WidgetId, buttons};
use services::Sheet;

const SCREEN: WidgetId = WidgetId::of("linterna.sheet", 0);

fn choice(index: usize) -> WidgetId {
    WidgetId::of("linterna.sheet.choice", index as u32)
}

/// The sheet that is up and the focus in it.
pub(super) struct Shown {
    sheet: Sheet,
    ui: UiState,
}

impl Shown {
    /// `old` if it shows this same sheet, or the sheet from the start.
    pub(super) fn update(old: Option<Shown>, sheet: Sheet) -> Shown {
        match old {
            Some(old) if old.sheet == sheet => old,
            _ => Shown {
                sheet,
                ui: UiState::default(),
            },
        }
    }

    pub(super) fn tree(&self) -> UiTree {
        let mut tree = UiTree::default();
        tree.begin(&self.ui);
        tree.capture_navigation(true);
        tree.modal(SCREEN, Place::safe(Anchor::Center), |n| {
            n.column(|n| {
                n.label(self.sheet.title.as_str()).class("heading");
                for line in &self.sheet.lines {
                    n.label(line.as_str()).max(560, u16::MAX);
                }
                for (i, label) in self.sheet.choices.iter().enumerate() {
                    n.button(choice(i), label.as_str()).width(Size::Px(400));
                }
            })
            .class("dialog")
            .gap(12)
            .padding([20, 24, 20, 24]);
        });
        tree
    }

    /// Takes in what the UI made of a tick's input, and returns the choice it presses, if any.
    pub(super) fn act(&mut self, tree: &UiTree, inputs: &Inputs) -> Option<usize> {
        let mut ctx = game::TickCtx::new(0, 0);
        match self.ui.apply(tree, inputs.ui, &mut ctx)? {
            game::widget::UiEvent::Activated(id) => {
                (0..self.sheet.choices.len()).find(|&i| choice(i) == id)
            }
            _ => None,
        }
    }
}

/// Whether any button is held, so a press can be told from one that began earlier.
pub(super) fn holds(inputs: &Inputs) -> bool {
    const LIFECYCLE: u16 = buttons::BACKGROUNDED | buttons::RESUMED;
    inputs.players.iter().any(|p| p.buttons & !LIFECYCLE != 0)
        || inputs.mouse.is_some_and(|m| m.buttons != 0)
}

/// What the game gets while a sheet has the player's input: only that the app left or came back, and its signal.
pub(super) fn withheld(inputs: &Inputs) -> Inputs {
    let mut kept = Inputs {
        signal: inputs.signal,
        ..Inputs::default()
    };
    kept.players[0].buttons =
        inputs.players[0].buttons & (buttons::BACKGROUNDED | buttons::RESUMED);
    kept
}
