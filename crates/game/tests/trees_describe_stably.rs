//! UI conformance test 3 (descriptions): `UiTree::describe` is stable text, one line per widget, the same for the
//! same state.

use fixed::{Fx, WorldPos};
use game::widget::{
    Anchor, Arg, Axis, Justify, Place, PromptControl, Size, SliderRange, SlotContent, Span, t,
    t_args,
};
use game::{
    Atlas, AtlasRect, AtlasSprite, ConfigError, DrawList, Game, Inputs, SpriteId, StateHasher,
    TickCtx, UiDir, UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoConfig {}

static RECTS: [AtlasRect; 1] = [AtlasRect {
    page: 0,
    x: 0,
    y: 0,
    w: 16,
    h: 16,
}];
static SPRITES: [AtlasSprite; 1] = [AtlasSprite::new("potion", 0, 1)];
static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &RECTS,
    sprites: &SPRITES,
};

fn potion() -> SpriteId {
    SpriteId::new(&ATLAS, 0)
}

struct Every;

impl Game for Every {
    type Config = NoConfig;
    type State = u32;
    const NAME: &'static str = "every";
    const TICK_RATE: u32 = 60;
    fn init(_config: &NoConfig, _seed: u32) -> Result<u32, ConfigError> {
        Ok(3)
    }
    fn tick(_state: &mut u32, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &u32, _h: &mut StateHasher) {}
    fn draw(_state: &u32, _out: &mut DrawList) {}
    fn view(_state: &u32) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn ui(state: &u32, ui: &mut UiTree) {
        let count = *state;
        ui.screen(
            WidgetId::of("hud", 0),
            Place::safe(Anchor::TopRight).offset(-8, 8),
            |n| {
                n.row(|n| {
                    n.label(t_args(
                        "hud.gold",
                        vec![
                            ("n", Arg::Int(i64::from(count))),
                            ("who", Arg::Text("Ada".into())),
                        ],
                    ))
                    .max_lines(1);
                    n.image(potion(), 2)
                        .width(Size::Px(32))
                        .height(Size::Px(32));
                    n.progress(Fx(49152)).width(Size::Percent(50));
                    n.spacer().width(Size::Fill(1));
                })
                .gap(4)
                .padding([2, 4, 2, 4])
                .justify(Justify::End)
                .align(Anchor::Center);
            },
        );
        let unit = WorldPos::from_units(Fx::from_int(3), Fx::from_int(-2));
        ui.screen(
            WidgetId::of("action", 0),
            Place::world(unit, Anchor::Left).offset(24, 0),
            |n| {
                n.column(|n| {
                    n.button(WidgetId::of("action.attack", 0), t("action.attack"))
                        .nav(UiDir::Down, WidgetId::of("action.wait", 0))
                        .order(1)
                        .alternate();
                    n.button(WidgetId::of("action.wait", 0), "Wait")
                        .enabled(false)
                        .tooltip(t("tip.wait"));
                })
                .class("menu")
                .wrap();
            },
        );
        ui.modal(
            WidgetId::of("settings", 0),
            Place::screen(Anchor::Center),
            |n| {
                n.tabs(
                    WidgetId::of("settings.tabs", 0),
                    &[t("tab.sound"), "Video".into()],
                    1,
                );
                n.toggle(WidgetId::of("settings.mute", 0), t("settings.mute"), true)
                    .selected(true);
                let range = SliderRange {
                    min: Fx::ZERO,
                    max: Fx::ONE,
                    step: Fx(6554),
                };
                n.slider(
                    WidgetId::of("settings.volume", 0),
                    t("settings.volume"),
                    Fx(32768),
                    range,
                );
                n.grid(2, |n| {
                    let item = SlotContent {
                        sprite: potion(),
                        frame: 1,
                        count: 3,
                        tags: 5,
                    };
                    n.slot(WidgetId::of("bag.slot", 0), Some(item), 0xff);
                    n.slot(WidgetId::of("bag.slot", 1), None, 1);
                });
                n.list(WidgetId::of("log", 0), |n| {
                    n.rich(vec![
                        Span::Text {
                            text: "Press ".into(),
                            color: None,
                        },
                        Span::Prompt(PromptControl::Confirm),
                        Span::Icon {
                            sprite: potion(),
                            frame: 0,
                        },
                        Span::Text {
                            text: t("log.go"),
                            color: Some("gold"),
                        },
                    ]);
                });
                n.scroll(WidgetId::of("pane", 0), Axis::Horizontal, |n| {
                    n.stack(|n| {
                        n.text_field(WidgetId::of("name", 0), "Ada \"Lovelace\"", 24)
                            .min(100, 0)
                            .max(400, 40);
                    });
                });
            },
        );
    }
}

#[test]
fn every_role_describes_on_one_line() {
    let tree = UiTree::of::<Every>(&3);
    let expected = "\
screen #847b3826 at=safe:topright-8+8
  row padding=[2, 4, 2, 4] gap=4 justify=end align=center
    label (t:hud.gold n=3 who=\"Ada\") lines=1
    image image=potion/2 width=32px height=32px
    progress =49152 width=50%
    spacer width=fill1
screen #760bdfef at=world([0, -1],[196608, 66977792]):left+24+0
  column wrap class=menu
    button #b42271ab t:action.attack alternate order=1 down=#1841e3da
    button #1841e3da \"Wait\" disabled tip=t:tip.wait
modal #26152388 at=screen:center+0+0
  tabs #df297dc6 [t:tab.sound, \"Video\"] =1
  toggle #573771b3 t:settings.mute =1 selected
  slider #a6c50a34 t:settings.volume =32768 in 0..=65536 step 6554
  grid columns=2
    slot #370f76a9 =potion/1 x3 tags=0x5 accepts=0xff
    slot #e6e33798 =empty accepts=0x1
  list #81555561
    rich [\"Press \", prompt:confirm, icon:potion/0, t:log.go@gold]
  scroll #54fbb15b horizontal
    stack
      text_field #1a193646 =\"Ada \\\"Lovelace\\\"\" max 24 min=[100, 0] max=[400, 40]
";
    assert_eq!(tree.describe(), expected);
    assert_eq!(UiTree::of::<Every>(&3).describe(), tree.describe());
    assert_ne!(UiTree::of::<Every>(&4).describe(), tree.describe());
    assert_eq!(tree.describe().lines().count(), tree.widgets().len());
    assert_eq!(UiTree::default().describe(), "");
}
