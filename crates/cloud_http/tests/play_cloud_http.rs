//! Through the facade's `cloud-http` feature a game signs a device in over HTTP and hands the backend to `Play::cloud`.
//! It lives here, with `linterna` as a dev-dependency, because `cloud-http` is off by default in `linterna` and the
//! gate tests each crate with its default features.

use linterna::saves::cloud_http::{AUTH_SLOT, HttpBackend};
use linterna::saves::{MemoryStore, SaveStore};

#[test]
fn a_game_with_no_sign_in_has_no_http_backend() {
    let mut store = MemoryStore::default();
    assert!(HttpBackend::signed_in(&store).unwrap().is_none());
    store
        .write(
            AUTH_SLOT,
            r#"{"url":"https://saves.example.com","player":"p","device":"d","token":"t"}"#,
        )
        .unwrap();
    let backend = HttpBackend::signed_in(&store).unwrap().unwrap();
    let play = linterna::play::<Idle>(()).saves_in(store).cloud(backend);
    assert!(play.has_cloud());
}

struct Idle;

impl linterna::prelude::Game for Idle {
    type Config = ();
    type State = ();
    const NAME: &'static str = "idle";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<(), linterna::prelude::ConfigError> {
        Ok(())
    }

    fn tick(_: &mut (), _: &linterna::prelude::Inputs, _: &mut linterna::prelude::TickCtx) {}

    fn hash(_: &(), _: &mut linterna::prelude::StateHasher) {}

    fn draw(_: &(), _: &mut linterna::prelude::DrawList) {}

    fn view(_: &()) -> linterna::prelude::View {
        linterna::prelude::View {
            center: linterna::prelude::WorldPos::default(),
            half_height: linterna::prelude::Fx::from_int(9),
        }
    }
}

impl linterna::saves::SaveGame for Idle {}
