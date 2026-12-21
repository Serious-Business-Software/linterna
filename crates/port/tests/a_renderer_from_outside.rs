//! A whole-frame renderer needs nothing from the engine but the two traits' types: one written here, as another
//! crate would write it, is handed a frame and answers for itself.

use fixed::{Fx, WorldPos};
use game::{DrawList, RenderPlan, View};
use port::{Features, RenderError, Renderer, ScreenInfo};
use render_core::game_frame::{FrameReport, GameFrame};

/// Shows nothing; it keeps what it was told.
struct Recorder {
    screen: Option<ScreenInfo>,
    ticks: Vec<u32>,
}

impl Renderer for Recorder {
    fn features(&self) -> Features {
        let mut features = Features::default();
        features.targets = true;
        features
    }

    fn resize(&mut self, screen: ScreenInfo) {
        self.screen = Some(screen);
    }

    fn draw(&mut self, frame: &GameFrame) -> Result<Option<FrameReport>, RenderError> {
        let Some(screen) = self.screen else {
            return Err(RenderError("no screen".into()));
        };
        if screen.size.contains(&0) {
            return Ok(None);
        }
        self.ticks.push(frame.tick);
        Ok(Some(FrameReport::default()))
    }
}

#[test]
fn a_renderer_can_be_written_and_boxed_outside_the_engine() {
    let mut renderer: Box<dyn Renderer> = Box::new(Recorder {
        screen: None,
        ticks: Vec::new(),
    });
    let (list, plan) = (DrawList::default(), RenderPlan::default());
    let view = View {
        center: WorldPos::default(),
        half_height: Fx::ONE,
    };
    let frame = GameFrame::still(&list, &plan, view, None, 255, 9, 60);
    assert_eq!(renderer.draw(&frame).unwrap_err().to_string(), "no screen");
    renderer.resize(ScreenInfo::new([0, 0]));
    assert_eq!(renderer.draw(&frame), Ok(None));
    renderer.resize(ScreenInfo::new([320, 180]));
    assert_eq!(renderer.draw(&frame), Ok(Some(FrameReport::default())));
    assert!(renderer.features().targets && !renderer.features().shadows);
    assert_eq!(renderer.read(), None);
}
