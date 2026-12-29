//! A game that digs plays the same where nothing in 3D is drawn: it is told so, the items are left out, and the picture
//! names what is missing.

use fixed::{Fx, StateHash, Vec3Fx, WorldPos3};
use game::d3::{
    CellSize3, DrawItem3d, DrawList3d, Field3, FieldDef3, FieldEdit3, FieldLook3d, Shape3, Shapes3d,
};
use game::one_bit::OneBit;
use game::progress::DrawCtx;
use game::session::Session;
use game::{Color, ConfigError, DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx};
use render_mono::{Kind, Painter, draw_ctx};

struct Digger;

impl Game for Digger {
    type Config = ();
    type State = Field3;
    const NAME: &'static str = "digger";
    const TICK_RATE: u32 = 50;
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    fn init(_: &(), _: u32) -> Result<Field3, ConfigError> {
        let def = FieldDef3 {
            cell: CellSize3::Half,
            samples: [32; 3],
            origin: WorldPos3::ORIGIN,
            base: Shape3::ground(Fx::from_int(8)),
            edited_chunks: 8,
        };
        Ok(Field3::new(def).expect("a small field"))
    }
    fn tick(field: &mut Field3, _: &Inputs, ctx: &mut TickCtx) {
        let m = Fx::from_int;
        let at = Vec3Fx::new(m(3 + ctx.tick() as i32), m(8), m(8));
        let ball = Shape3::ball(m(2)).at(at);
        field.edit(&FieldEdit3::carve(ball)).expect("room for all");
    }
    fn hash(field: &Field3, h: &mut StateHasher) {
        h.write(field);
    }
    fn draw_with(_: &Field3, ctx: &DrawCtx, out: &mut DrawList) {
        // A game without the picture of its ground can draw a map in its place.
        if ctx.shapes_3d == Shapes3d::Missing {
            let map = DrawItem::Rect {
                center: Default::default(),
                half: fixed::Vec2Fx::new(Fx::ONE, Fx::ONE),
                color: Color::White,
            };
            out.push(1, false, map);
        }
    }
    fn draw_3d(field: &Field3, out: &mut DrawList3d) {
        let item = DrawItem3d::Field {
            field: field.clone(),
            look: FieldLook3d::colors(&[Color::White]),
            cast_shadows: true,
        };
        out.push(1, item);
    }
}

fn play(mut each: impl FnMut(&Field3, u32)) -> Vec<StateHash> {
    let mut session = Session::<Digger>::new((), 1, 10).unwrap();
    let tick = |_| {
        let hash = session.step(&Inputs::default());
        each(session.state(), session.tick_index());
        hash
    };
    (0..10).map(tick).collect()
}

#[test]
fn a_dig_plays_the_same_without_its_picture() {
    assert_eq!(draw_ctx::<Digger>(0).shapes_3d, Shapes3d::Missing);
    assert_eq!(DrawCtx::plain().shapes_3d, Shapes3d::Full);
    assert!(Shapes3d::Missing < Shapes3d::Simpler && Shapes3d::Simpler < Shapes3d::Full);
    let mut painter = Painter::new::<Digger>().unwrap();
    let drawn = play(|field, tick| {
        painter.draw::<Digger>(field, tick);
        let found: Vec<_> = painter.report().found().collect();
        assert_eq!(found, [(Kind::Solid, 1)], "named once a picture");
        assert_eq!(painter.renderer().work().items, 1, "the map");
    });
    assert_eq!(drawn, play(|_, _| ()));
}
