//! Text only a host's service knows, such as a price in the player's currency, is declared by the game and filled in
//! by the host: the service's words, a stand-in while it has none yet, and the test words where there is no service.

use game::widget::{Anchor, Place, TextRef, UiTree};
use game::{DrawItem, DrawList, UiState, View, WidgetId};
use ui::{Host, Strings, Theme, UiEnv};

fn price() -> TextRef {
    TextRef::Service {
        key: "store.price",
        id: 3,
        test: "$4.99".into(),
        meanwhile: "...".into(),
    }
}

fn env(services: Option<&[(&'static str, u32, &str)]>) -> UiEnv {
    let texts = |all: &[(&'static str, u32, &str)]| {
        all.iter()
            .map(|(key, id, text)| ((*key, *id), (*text).to_string()))
            .collect()
    };
    UiEnv {
        service_text: services.map(texts),
        ..UiEnv::headless()
    }
}

#[test]
fn a_service_text_is_the_services_or_a_stand_in() {
    let shown = |env: &UiEnv| Strings::of(None, env).text(&price());
    assert_eq!(
        shown(&env(None)),
        "$4.99",
        "no services: a test or a capture"
    );
    assert_eq!(shown(&env(Some(&[]))), "...", "not known yet");
    let other = [("store.price", 2, "1 kr"), ("store.title", 3, "Gems")];
    assert_eq!(shown(&env(Some(&other))), "...");
    assert_eq!(shown(&env(Some(&[("store.price", 3, "49 kr")]))), "49 kr");
}

#[test]
fn the_host_draws_it_and_the_tree_names_it() {
    let mut tree = UiTree::default();
    tree.begin(&UiState::default());
    tree.screen(
        WidgetId::of("shop", 0),
        Place::screen(Anchor::Center),
        |n| {
            n.button(WidgetId::of("buy", 0), price());
        },
    );
    assert!(tree.describe().contains("service:store.price[3]"));
    assert_eq!(
        tree.service_texts().collect::<Vec<_>>(),
        [("store.price", 3)]
    );

    let mut host = Host::new(
        Theme::default(),
        None,
        env(Some(&[("store.price", 3, "49 kr")])),
        60,
    );
    let mut out = DrawList::default();
    let camera = View {
        center: fixed::WorldPos::default(),
        half_height: fixed::Fx::from_int(9),
    };
    host.draw(&tree, &camera, &mut out);
    let drawn = out
        .items()
        .iter()
        .any(|(_, _, item)| matches!(item, DrawItem::Text { text, .. } if text == "49 kr"));
    assert!(drawn);
}
