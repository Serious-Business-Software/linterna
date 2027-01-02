//! Per-character runtime for [`AnimController3d`]: transitions, crossfades, sync, root motion and pose evaluation.

use crate::anim::{FiredEvent3d, Pose3dEval};
use crate::data::SkeletonData3d;
use crate::graph::{
    AnimController3d, AnimGraph3d, AnimNodeId, AnimParams3d, AnimSource3d, AnimStepEvent, EvalCtx,
    cond_met,
};
use crate::root_motion::{
    RootMotion3d, extract_clip_root_motion, extract_sync_root_motion, strip_root_motion,
};
use crate::sync::{SyncClock3d, SyncPhase3d, fire_events};
use ai::{MachineState, TransitionRecord};
use fixed::{Fx, Vec2Fx};
use game::StateHasher;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct NodeClock {
    node: AnimNodeId,
    sync: SyncClock3d,
    clip_us: u64,
    clip_finished: bool,
    start_pending: bool,
}

impl NodeClock {
    const fn new(node: AnimNodeId, phase: SyncPhase3d) -> Self {
        Self {
            node,
            sync: SyncClock3d::at_phase(phase),
            clip_us: 0,
            clip_finished: false,
            start_pending: true,
        }
    }
}

/// Per-character runtime state of an [`AnimController3d`]: serializable and deterministically hashable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimGraphState3d {
    machine: MachineState<AnimNodeId, AnimStepEvent>,
    current: NodeClock,
    prev: Option<NodeClock>,
    mix_elapsed: u32,
    mix_ticks: u32,
}

impl AnimController3d {
    /// Creates the per-character runtime starting at `self.graph().initial`.
    pub fn start(&self) -> AnimGraphState3d {
        AnimGraphState3d {
            machine: self.machine.start(self.graph.initial),
            current: NodeClock::new(self.graph.initial, SyncPhase3d::ZERO),
            prev: None,
            mix_elapsed: 0,
            mix_ticks: 0,
        }
    }
}

impl AnimGraphState3d {
    pub fn state(&self) -> AnimNodeId {
        self.machine.state()
    }

    pub fn ticks_in_state(&self) -> u32 {
        self.machine.ticks_in_state()
    }

    pub fn history(&self) -> &[TransitionRecord<AnimNodeId, AnimStepEvent>] {
        self.machine.history()
    }

    /// Evaluates transitions, advances active and crossfading states, emits events and returns blended root motion.
    pub fn step(
        &mut self,
        ctrl: &AnimController3d,
        rig: &SkeletonData3d,
        params: &mut AnimParams3d,
        tick_rate: u32,
        out_events: &mut Vec<FiredEvent3d>,
    ) -> RootMotion3d {
        let mut ctx = EvalCtx {
            params: params.clone(),
            ticks_in_state: self.machine.ticks_in_state(),
            clip_finished: self.current.clip_finished,
        };
        if let Ok(rec) = ctrl
            .machine
            .send(&mut self.machine, AnimStepEvent, &mut ctx)
        {
            let tr = ctrl
                .graph
                .transitions
                .iter()
                .find(|t| t.from == rec.from && t.to == rec.to && cond_met(&t.condition, &ctx));
            let (mix, sync) = tr.map_or((0, false), |t| (t.mix_ticks, t.sync_phase));
            let phase = if sync {
                self.current.sync.phase()
            } else {
                SyncPhase3d::ZERO
            };
            let next = NodeClock::new(rec.to, phase);
            if mix > 0 {
                (self.prev, self.current, self.mix_elapsed, self.mix_ticks) =
                    (Some(self.current), next, 0, mix);
            } else {
                (self.prev, self.current, self.mix_elapsed, self.mix_ticks) = (None, next, 0, 0);
            }
        }
        self.machine.tick();
        params.clear_triggers();

        let cur_rm = step_node(
            &mut self.current,
            &ctrl.graph,
            rig,
            params,
            tick_rate,
            Some(out_events),
        );
        if let Some(ref mut prev) = self.prev {
            let prev_rm = step_node(prev, &ctrl.graph, rig, params, tick_rate, None);
            self.mix_elapsed += 1;
            let a = mix_alpha(self.mix_elapsed, self.mix_ticks);
            if self.mix_elapsed >= self.mix_ticks {
                (self.prev, self.mix_elapsed, self.mix_ticks) = (None, 0, 0);
            }
            RootMotion3d::blend(prev_rm, cur_rm, a)
        } else {
            cur_rm
        }
    }

    /// Evaluates the current pose (crossfading from the outgoing state when active) and strips root motion if configured.
    pub fn evaluate(
        &self,
        ctrl: &AnimController3d,
        rig: &SkeletonData3d,
        params: &AnimParams3d,
    ) -> Pose3dEval {
        let mut pose = eval_node(self.current, &ctrl.graph, rig, params);
        if let Some(prev) = self.prev
            && self.mix_ticks > 0
        {
            let prev_pose = eval_node(prev, &ctrl.graph, rig, params);
            pose = prev_pose.blend(&pose, mix_alpha(self.mix_elapsed, self.mix_ticks));
        }
        if let Some(cfg) = &ctrl.graph.root_motion {
            strip_root_motion(rig, cfg, &mut pose);
        }
        pose
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        self.machine.hash(h);
        h.write_u32(self.mix_elapsed);
        h.write_u32(self.mix_ticks);
        h.write_u32(u32::from(self.prev.is_some()));
        for c in [Some(self.current), self.prev].into_iter().flatten() {
            h.write_u32(u32::from(c.node.0));
            c.sync.hash_into(h);
            h.write_u32((c.clip_us >> 32) as u32);
            h.write_u32(c.clip_us as u32);
            h.write_u32(u32::from(c.clip_finished) | (u32::from(c.start_pending) << 1));
        }
    }
}

fn mix_alpha(elapsed: u32, ticks: u32) -> Fx {
    if ticks == 0 {
        return Fx::ONE;
    }
    Fx(((i64::from(elapsed) << 16) / i64::from(ticks)).clamp(0, i64::from(Fx::ONE.0)) as i32)
}

fn step_node(
    clock: &mut NodeClock,
    graph: &AnimGraph3d,
    rig: &SkeletonData3d,
    params: &AnimParams3d,
    tick_rate: u32,
    out_events: Option<&mut Vec<FiredEvent3d>>,
) -> RootMotion3d {
    let Some(def) = graph.states.get(usize::from(clock.node.0)) else {
        return RootMotion3d::ZERO;
    };
    let mut discard = Vec::new();
    let evs = out_events.unwrap_or(&mut discard);
    match &def.source {
        &AnimSource3d::Clip {
            clip,
            looped,
            speed,
        } => {
            let Some(data) = rig.clip(clip) else {
                return RootMotion3d::ZERO;
            };
            let dur = data.duration_us;
            let dt = ((1_000_000u128 * u128::from(speed.0.max(0) as u32)
                / u128::from(tick_rate.max(1)))
                >> 16) as u64;
            let prev = clock.clip_us;
            let start_ok = std::mem::replace(&mut clock.start_pending, false);
            let (next, wraps) = if dur == 0 {
                clock.clip_finished = !looped;
                (0, 0)
            } else if looped {
                let total = prev.saturating_add(dt);
                let n = total % dur;
                clock.sync.set_phase(SyncPhase3d(
                    ((u128::from(n) << 32) / u128::from(dur)) as u32,
                ));
                (n, (total / dur) as u32)
            } else {
                let n = prev.saturating_add(dt).min(dur);
                clock.clip_finished = n >= dur;
                (n, 0)
            };
            clock.clip_us = next;
            fire_events(data, clip, 0, start_ok, prev, next, wraps, evs);
            graph.root_motion.map_or(RootMotion3d::ZERO, |cfg| {
                extract_clip_root_motion(rig, &cfg, clip, prev, next, wraps)
            })
        }
        AnimSource3d::Blend1d {
            space,
            param,
            markers,
        } => {
            let samples = space.weights(params.get(*param));
            let step =
                clock
                    .sync
                    .advance(rig, &samples, markers, tick_rate, graph.event_mode, 0, evs);
            graph.root_motion.map_or(RootMotion3d::ZERO, |cfg| {
                extract_sync_root_motion(rig, &cfg, &step)
            })
        }
        AnimSource3d::Blend2d {
            space,
            param_x,
            param_y,
            markers,
        } => {
            let samples = space.weights(Vec2Fx::new(params.get(*param_x), params.get(*param_y)));
            let step =
                clock
                    .sync
                    .advance(rig, &samples, markers, tick_rate, graph.event_mode, 0, evs);
            graph.root_motion.map_or(RootMotion3d::ZERO, |cfg| {
                extract_sync_root_motion(rig, &cfg, &step)
            })
        }
    }
}

fn eval_node(
    clock: NodeClock,
    graph: &AnimGraph3d,
    rig: &SkeletonData3d,
    params: &AnimParams3d,
) -> Pose3dEval {
    let Some(def) = graph.states.get(usize::from(clock.node.0)) else {
        return rig.setup_pose_eval();
    };
    match &def.source {
        &AnimSource3d::Clip { clip, .. } => {
            let mut pose = rig.setup_pose_eval();
            if let Some(c) = rig.clip(clip) {
                c.sample(clock.clip_us, &mut pose.local, &mut pose.morphs);
            }
            pose
        }
        AnimSource3d::Blend1d {
            space,
            param,
            markers,
        } => clock
            .sync
            .sample_pose(rig, &space.weights(params.get(*param)), markers),
        AnimSource3d::Blend2d {
            space,
            param_x,
            param_y,
            markers,
        } => {
            let q = Vec2Fx::new(params.get(*param_x), params.get(*param_y));
            clock.sync.sample_pose(rig, &space.weights(q), markers)
        }
    }
}
