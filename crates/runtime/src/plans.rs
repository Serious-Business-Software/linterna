//! The render plans a runner keeps beside its two draw lists.

use game::{Game, RenderPlan};

/// The previous and the current tick's render plans, kept exactly as a runner keeps its `prev` and `curr` draw
/// lists (render contract, Fixed rule 1), so the renderer can pair a target's own list across ticks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plans {
    pub prev: RenderPlan,
    pub curr: RenderPlan,
}

impl Plans {
    /// Both plans from `state`, as at the start of a run or after a restart.
    pub fn new<G: Game>(state: &G::State) -> Plans {
        let mut curr = RenderPlan::default();
        G::render(state, &mut curr);
        Plans {
            prev: curr.clone(),
            curr,
        }
    }

    /// After a tick: the current plan becomes the previous one and the current one is rebuilt from `state` on a
    /// cleared plan.
    pub fn advance<G: Game>(&mut self, state: &G::State) {
        std::mem::swap(&mut self.prev, &mut self.curr);
        self.curr.clear();
        G::render(state, &mut self.curr);
    }
}
