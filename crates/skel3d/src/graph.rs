//! Plain-data 3D animation graph schema, validation and [`ai::StateMachine`] compiler.

use crate::blend::{BlendSpace1d, fx_serde};
use crate::blend2d::BlendSpace2d;
use crate::data::{Clip3dId, Skel3dError, SkeletonData3d};
use crate::root_motion::RootMotionConfig3d;
use crate::sync::SyncEventMode3d;
use crate::timeline::Event3dId;
use ai::StateMachine;
use fixed::Fx;
use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct AnimNodeId(pub u16);

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Param3dId(pub u16);

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct Trigger3dId(pub u16);

/// Tick-evaluation event sent to the underlying [`ai::StateMachine`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimStepEvent;

/// What an animation graph state plays.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimSource3d {
    Clip {
        clip: Clip3dId,
        looped: bool,
        #[serde(with = "fx_serde")]
        speed: Fx,
    },
    Blend1d {
        space: BlendSpace1d,
        param: Param3dId,
        #[serde(default)]
        markers: Vec<Event3dId>,
    },
    Blend2d {
        space: BlendSpace2d,
        param_x: Param3dId,
        param_y: Param3dId,
        #[serde(default)]
        markers: Vec<Event3dId>,
    },
}

/// One named state in an [`AnimGraph3d`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimStateDef3d {
    pub name: String,
    pub source: AnimSource3d,
}

/// Plain-data transition guard evaluated against parameters, triggers and state time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimCondition3d {
    Always,
    Greater {
        param: Param3dId,
        #[serde(with = "fx_serde")]
        value: Fx,
    },
    Less {
        param: Param3dId,
        #[serde(with = "fx_serde")]
        value: Fx,
    },
    AtLeast {
        param: Param3dId,
        #[serde(with = "fx_serde")]
        value: Fx,
    },
    AtMost {
        param: Param3dId,
        #[serde(with = "fx_serde")]
        value: Fx,
    },
    Trigger(Trigger3dId),
    AfterTicks(u32),
    ClipFinished,
    All(Vec<AnimCondition3d>),
    Any(Vec<AnimCondition3d>),
}

/// A guarded transition between two states with crossfade duration and optional phase sync.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimTransition3d {
    pub from: AnimNodeId,
    pub to: AnimNodeId,
    pub condition: AnimCondition3d,
    pub mix_ticks: u32,
    #[serde(default)]
    pub sync_phase: bool,
}

/// Plain-data animation graph definition (serializable, comparable, compiled once per rig).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimGraph3d {
    pub params: Vec<String>,
    pub triggers: Vec<String>,
    pub states: Vec<AnimStateDef3d>,
    pub transitions: Vec<AnimTransition3d>,
    pub initial: AnimNodeId,
    pub root_motion: Option<RootMotionConfig3d>,
    #[serde(default)]
    pub event_mode: SyncEventMode3d,
}

/// Per-character fixed-point parameter and one-tick trigger values driving an [`AnimController3d`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimParams3d {
    #[serde(with = "crate::data::fx_vec_serde")]
    values: Vec<Fx>,
    triggers: Vec<bool>,
}

impl AnimParams3d {
    pub fn new(graph: &AnimGraph3d) -> Self {
        let (values, triggers) = (
            vec![Fx::ZERO; graph.params.len()],
            vec![false; graph.triggers.len()],
        );
        Self { values, triggers }
    }
    pub fn set(&mut self, id: Param3dId, value: Fx) {
        if let Some(s) = self.values.get_mut(id.0 as usize) {
            *s = value;
        }
    }
    pub fn get(&self, id: Param3dId) -> Fx {
        self.values.get(id.0 as usize).copied().unwrap_or(Fx::ZERO)
    }
    pub fn fire(&mut self, id: Trigger3dId) {
        if let Some(s) = self.triggers.get_mut(id.0 as usize) {
            *s = true;
        }
    }
    pub fn clear_triggers(&mut self) {
        self.triggers.fill(false);
    }
    pub(crate) fn triggered(&self, id: Trigger3dId) -> bool {
        self.triggers.get(id.0 as usize).copied().unwrap_or(false)
    }
}

pub(crate) struct EvalCtx {
    pub(crate) params: AnimParams3d,
    pub(crate) ticks_in_state: u32,
    pub(crate) clip_finished: bool,
}

/// Validated, compiled animation graph backed by [`ai::StateMachine`].
#[derive(Clone)]
pub struct AnimController3d {
    pub(crate) graph: AnimGraph3d,
    pub(crate) machine: StateMachine<AnimNodeId, AnimStepEvent, EvalCtx>,
}

impl AnimController3d {
    pub fn graph(&self) -> &AnimGraph3d {
        &self.graph
    }

    /// Queries the compiled [`ai::StateMachine`] for the next state from `from`, if any guard fires.
    pub fn next_state(
        &self,
        from: AnimNodeId,
        params: &AnimParams3d,
        ticks_in_state: u32,
        clip_finished: bool,
    ) -> Option<AnimNodeId> {
        let mut rt = self.machine.start(from);
        let mut ctx = EvalCtx {
            params: params.clone(),
            ticks_in_state,
            clip_finished,
        };
        self.machine
            .send(&mut rt, AnimStepEvent, &mut ctx)
            .ok()
            .map(|r| r.to)
    }
}

fn find_u16(list: &[String], name: &str) -> Option<u16> {
    list.iter().position(|s| s == name).map(|i| i as u16)
}

impl AnimGraph3d {
    pub fn state_id(&self, name: &str) -> Option<AnimNodeId> {
        self.states
            .iter()
            .position(|s| s.name == name)
            .map(|i| AnimNodeId(i as u16))
    }

    pub fn param_id(&self, name: &str) -> Option<Param3dId> {
        find_u16(&self.params, name).map(Param3dId)
    }

    pub fn trigger_id(&self, name: &str) -> Option<Trigger3dId> {
        find_u16(&self.triggers, name).map(Trigger3dId)
    }

    /// Validates every state, clip, parameter and trigger reference and compiles the [`ai::StateMachine`].
    pub fn compile(&self, rig: &SkeletonData3d) -> Result<AnimController3d, Skel3dError> {
        let err = |problem| Err(Skel3dError::InvalidBlendSpace { problem });
        let (n, np) = (self.states.len(), self.params.len());
        if n == 0 || usize::from(self.initial.0) >= n {
            return err("graph initial state is out of range");
        }
        for s in &self.states {
            let ok = match &s.source {
                AnimSource3d::Clip { clip, speed, .. } => {
                    rig.clip(*clip).is_some() && *speed >= Fx::ZERO
                }
                AnimSource3d::Blend1d { space, param, .. } => {
                    usize::from(param.0) < np
                        && space.points().iter().all(|p| rig.clip(p.clip).is_some())
                }
                AnimSource3d::Blend2d {
                    space,
                    param_x,
                    param_y,
                    ..
                } => {
                    usize::from(param_x.0) < np
                        && usize::from(param_y.0) < np
                        && space.points().iter().all(|p| rig.clip(p.clip).is_some())
                }
            };
            if !ok {
                return err("state references unknown clip, parameter or negative speed");
            }
        }
        let mut machine = StateMachine::new();
        for t in &self.transitions {
            if usize::from(t.from.0) >= n
                || usize::from(t.to.0) >= n
                || !valid_cond(&t.condition, self)
            {
                return err("transition references unknown state, param or trigger");
            }
            let cond = t.condition.clone();
            machine =
                machine.transition_if(t.from, AnimStepEvent, t.to, move |ctx| cond_met(&cond, ctx));
        }
        Ok(AnimController3d {
            graph: self.clone(),
            machine,
        })
    }
}

fn valid_cond(c: &AnimCondition3d, g: &AnimGraph3d) -> bool {
    use AnimCondition3d::*;
    match c {
        Always | AfterTicks(_) | ClipFinished => true,
        Greater { param, .. }
        | Less { param, .. }
        | AtLeast { param, .. }
        | AtMost { param, .. } => usize::from(param.0) < g.params.len(),
        Trigger(t) => usize::from(t.0) < g.triggers.len(),
        All(v) | Any(v) => v.iter().all(|x| valid_cond(x, g)),
    }
}

pub(crate) fn cond_met(c: &AnimCondition3d, ctx: &EvalCtx) -> bool {
    use AnimCondition3d::*;
    match c {
        Always => true,
        Greater { param, value } => ctx.params.get(*param) > *value,
        Less { param, value } => ctx.params.get(*param) < *value,
        AtLeast { param, value } => ctx.params.get(*param) >= *value,
        AtMost { param, value } => ctx.params.get(*param) <= *value,
        Trigger(t) => ctx.params.triggered(*t),
        AfterTicks(n) => ctx.ticks_in_state >= *n,
        ClipFinished => ctx.clip_finished,
        All(v) => v.iter().all(|x| cond_met(x, ctx)),
        Any(v) => v.iter().any(|x| cond_met(x, ctx)),
    }
}
