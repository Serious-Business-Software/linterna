//! Data-driven behaviour trees. A tree is built once and each agent owns a small runtime.

use game::StateHasher;
use serde::{Deserialize, Serialize};

/// The result of ticking a behaviour tree node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Success,
    Failure,
    Running,
}

/// How a parallel node decides when it is done.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParallelPolicy {
    /// Succeed as soon as one child succeeds; fail when every child fails.
    SucceedOnOne,
    /// Succeed when every child succeeds; fail as soon as one child fails.
    SucceedOnAll,
}

/// A leaf of a behaviour tree. The game supplies conditions and actions through this trait.
pub trait Leaf<C> {
    fn tick(&self, ctx: &mut C) -> Status;
}

struct ConditionLeaf<F>(F);

impl<C, F: Fn(&C) -> bool> Leaf<C> for ConditionLeaf<F> {
    fn tick(&self, ctx: &mut C) -> Status {
        if (self.0)(ctx) {
            Status::Success
        } else {
            Status::Failure
        }
    }
}

struct ActionLeaf<F>(F);

impl<C, F: Fn(&mut C) -> Status> Leaf<C> for ActionLeaf<F> {
    fn tick(&self, ctx: &mut C) -> Status {
        (self.0)(ctx)
    }
}

enum Node<C> {
    Leaf(Box<dyn Leaf<C>>),
    Sequence(Vec<usize>),
    Selector(Vec<usize>),
    Parallel {
        policy: ParallelPolicy,
        children: Vec<usize>,
    },
    Inverter(usize),
    Succeeder(usize),
    Repeat {
        child: usize,
        times: Option<u32>,
    },
    Cooldown {
        child: usize,
        ticks: u32,
    },
    Timeout {
        child: usize,
        ticks: u32,
    },
}

const MAX_REPEAT_PER_TICK: u32 = 256;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
struct NodeRuntime {
    running_child: Option<u32>,
    repeat_count: u32,
    cooldown_left: u32,
    timeout_elapsed: u32,
    timeout_active: bool,
    parallel: Vec<u8>,
}

/// The per-agent runtime of a [`BehaviorTree`]. It records which child is running and the
/// counters and timers owned by decorators. It is serializable and hashable, while the tree
/// definition is shared.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeRuntime {
    nodes: Vec<NodeRuntime>,
}

impl TreeRuntime {
    /// Creates an empty runtime for one agent of `tree`.
    pub fn with_tree<C>(tree: &BehaviorTree<C>) -> TreeRuntime {
        TreeRuntime {
            nodes: vec![NodeRuntime::default(); tree.nodes.len()],
        }
    }

    /// The number of node slots in this runtime.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Whether this runtime has no node slots.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Folds the runtime into a state hash, in node order.
    #[allow(clippy::should_implement_trait)]
    pub fn hash(&self, h: &mut StateHasher) {
        h.write_u32(self.nodes.len() as u32);
        for node in &self.nodes {
            h.write_u32(node.running_child.map_or(0, |id| id + 1));
            h.write_u32(node.repeat_count);
            h.write_u32(node.cooldown_left);
            h.write_u32(node.timeout_elapsed);
            h.write_u32(u32::from(node.timeout_active));
            h.write_u32(node.parallel.len() as u32);
            for &status in &node.parallel {
                h.write_u32(u32::from(status));
            }
        }
    }
}

/// A behaviour tree definition. Build it in code with [`BehaviorTree::builder`].
pub struct BehaviorTree<C> {
    nodes: Vec<Node<C>>,
    root: usize,
}

impl<C> BehaviorTree<C> {
    /// Starts a fluent tree builder.
    pub fn builder() -> TreeBuilder<C> {
        TreeBuilder::new()
    }

    /// Creates an empty runtime for one agent.
    pub fn runtime(&self) -> TreeRuntime {
        TreeRuntime::with_tree(self)
    }

    /// Ticks the tree once, resuming any running child.
    pub fn tick(&self, runtime: &mut TreeRuntime, ctx: &mut C) -> Status {
        assert_eq!(
            runtime.nodes.len(),
            self.nodes.len(),
            "runtime does not belong to this tree"
        );
        self.tick_node(runtime, self.root, ctx)
    }

    fn tick_node(&self, runtime: &mut TreeRuntime, id: usize, ctx: &mut C) -> Status {
        match &self.nodes[id] {
            Node::Leaf(leaf) => leaf.tick(ctx),
            Node::Sequence(children) => self.tick_sequence(runtime, id, children, ctx),
            Node::Selector(children) => self.tick_selector(runtime, id, children, ctx),
            Node::Parallel { policy, children } => {
                self.tick_parallel(runtime, id, *policy, children, ctx)
            }
            Node::Inverter(child) => match self.tick_node(runtime, *child, ctx) {
                Status::Success => Status::Failure,
                Status::Failure => Status::Success,
                Status::Running => Status::Running,
            },
            Node::Succeeder(child) => match self.tick_node(runtime, *child, ctx) {
                Status::Success | Status::Failure => Status::Success,
                Status::Running => Status::Running,
            },
            Node::Repeat { child, times } => self.tick_repeat(runtime, id, *child, *times, ctx),
            Node::Cooldown { child, ticks } => self.tick_cooldown(runtime, id, *child, *ticks, ctx),
            Node::Timeout { child, ticks } => self.tick_timeout(runtime, id, *child, *ticks, ctx),
        }
    }

    fn tick_repeat(
        &self,
        runtime: &mut TreeRuntime,
        id: usize,
        child: usize,
        times: Option<u32>,
        ctx: &mut C,
    ) -> Status {
        let mut count = runtime.nodes[id].repeat_count;
        let mut iterations = 0;
        loop {
            if let Some(limit) = times
                && count >= limit
            {
                runtime.nodes[id].repeat_count = 0;
                return Status::Success;
            }
            match self.tick_node(runtime, child, ctx) {
                Status::Running => {
                    runtime.nodes[id].repeat_count = count;
                    return Status::Running;
                }
                Status::Failure => {
                    runtime.nodes[id].repeat_count = 0;
                    return if times.is_some() {
                        Status::Failure
                    } else {
                        Status::Success
                    };
                }
                Status::Success => {
                    count = count.saturating_add(1);
                    runtime.nodes[id].repeat_count = count;
                    iterations += 1;
                    if iterations >= MAX_REPEAT_PER_TICK {
                        return Status::Running;
                    }
                }
            }
        }
    }

    fn tick_cooldown(
        &self,
        runtime: &mut TreeRuntime,
        id: usize,
        child: usize,
        ticks: u32,
        ctx: &mut C,
    ) -> Status {
        if runtime.nodes[id].cooldown_left > 0 {
            runtime.nodes[id].cooldown_left -= 1;
            return Status::Failure;
        }
        let status = self.tick_node(runtime, child, ctx);
        if status != Status::Running {
            runtime.nodes[id].cooldown_left = ticks;
        }
        status
    }

    fn tick_timeout(
        &self,
        runtime: &mut TreeRuntime,
        id: usize,
        child: usize,
        ticks: u32,
        ctx: &mut C,
    ) -> Status {
        if !runtime.nodes[id].timeout_active {
            runtime.nodes[id].timeout_active = true;
            runtime.nodes[id].timeout_elapsed = 0;
        }
        match self.tick_node(runtime, child, ctx) {
            Status::Running => {
                let elapsed = runtime.nodes[id].timeout_elapsed.saturating_add(1);
                runtime.nodes[id].timeout_elapsed = elapsed;
                if elapsed >= ticks {
                    runtime.nodes[id].timeout_active = false;
                    runtime.nodes[id].timeout_elapsed = 0;
                    self.reset_subtree(runtime, child);
                    Status::Failure
                } else {
                    Status::Running
                }
            }
            status => {
                runtime.nodes[id].timeout_active = false;
                runtime.nodes[id].timeout_elapsed = 0;
                status
            }
        }
    }

    fn tick_sequence(
        &self,
        runtime: &mut TreeRuntime,
        id: usize,
        children: &[usize],
        ctx: &mut C,
    ) -> Status {
        let mut index = runtime.nodes[id]
            .running_child
            .map_or(0, |child| child as usize);
        while index < children.len() {
            match self.tick_node(runtime, children[index], ctx) {
                Status::Success => index += 1,
                Status::Running => {
                    runtime.nodes[id].running_child = Some(index as u32);
                    return Status::Running;
                }
                Status::Failure => {
                    runtime.nodes[id].running_child = None;
                    return Status::Failure;
                }
            }
        }
        runtime.nodes[id].running_child = None;
        Status::Success
    }

    fn tick_selector(
        &self,
        runtime: &mut TreeRuntime,
        id: usize,
        children: &[usize],
        ctx: &mut C,
    ) -> Status {
        let mut index = runtime.nodes[id]
            .running_child
            .map_or(0, |child| child as usize);
        while index < children.len() {
            match self.tick_node(runtime, children[index], ctx) {
                Status::Failure => index += 1,
                Status::Running => {
                    runtime.nodes[id].running_child = Some(index as u32);
                    return Status::Running;
                }
                Status::Success => {
                    runtime.nodes[id].running_child = None;
                    return Status::Success;
                }
            }
        }
        runtime.nodes[id].running_child = None;
        Status::Failure
    }

    fn tick_parallel(
        &self,
        runtime: &mut TreeRuntime,
        id: usize,
        policy: ParallelPolicy,
        children: &[usize],
        ctx: &mut C,
    ) -> Status {
        let count = children.len();
        if runtime.nodes[id].parallel.len() != count {
            runtime.nodes[id].parallel = vec![0; count];
        }
        for (index, &child) in children.iter().enumerate() {
            if runtime.nodes[id].parallel[index] != 0 {
                continue;
            }
            let status = self.tick_node(runtime, child, ctx);
            runtime.nodes[id].parallel[index] = match status {
                Status::Running => 0,
                Status::Success => 1,
                Status::Failure => 2,
            };
        }

        let states = &runtime.nodes[id].parallel;
        let any_success = states.contains(&1);
        let any_failure = states.contains(&2);
        let all_success = states.iter().all(|&state| state == 1);
        let all_failure = states.iter().all(|&state| state == 2);
        let result = match policy {
            ParallelPolicy::SucceedOnOne => {
                if any_success {
                    Status::Success
                } else if all_failure {
                    Status::Failure
                } else {
                    Status::Running
                }
            }
            ParallelPolicy::SucceedOnAll => {
                if any_failure {
                    Status::Failure
                } else if all_success {
                    Status::Success
                } else {
                    Status::Running
                }
            }
        };
        if result != Status::Running {
            for (index, &child) in children.iter().enumerate() {
                if runtime.nodes[id].parallel[index] == 0 {
                    self.reset_subtree(runtime, child);
                }
            }
            runtime.nodes[id].parallel.fill(0);
        }
        result
    }

    fn reset_subtree(&self, runtime: &mut TreeRuntime, id: usize) {
        runtime.nodes[id] = NodeRuntime::default();
        match &self.nodes[id] {
            Node::Leaf(_) => {}
            Node::Sequence(children) | Node::Selector(children) => {
                for &child in children {
                    self.reset_subtree(runtime, child);
                }
            }
            Node::Parallel { children, .. } => {
                for &child in children {
                    self.reset_subtree(runtime, child);
                }
            }
            Node::Inverter(child)
            | Node::Succeeder(child)
            | Node::Repeat { child, .. }
            | Node::Cooldown { child, .. }
            | Node::Timeout { child, .. } => self.reset_subtree(runtime, *child),
        }
    }
}

enum CompositeKind {
    Sequence,
    Selector,
    Parallel(ParallelPolicy),
}

enum UnaryKind {
    Inverter,
    Succeeder,
    Repeat(Option<u32>),
    Cooldown(u32),
    Timeout(u32),
}

enum BuildNode<C> {
    Leaf(Box<dyn Leaf<C>>),
    Composite(CompositeKind, Vec<BuildNode<C>>),
    Unary(UnaryKind, Box<BuildNode<C>>),
}

enum Frame<C> {
    Composite(CompositeKind, Vec<BuildNode<C>>),
    Unary(UnaryKind, Option<Box<BuildNode<C>>>),
}

/// A fluent builder for a [`BehaviorTree`]. Call `end` to close a node, or let `build` close
/// every open node.
pub struct TreeBuilder<C> {
    stack: Vec<Frame<C>>,
    root: Option<BuildNode<C>>,
}

impl<C> TreeBuilder<C> {
    fn new() -> Self {
        Self {
            stack: Vec::new(),
            root: None,
        }
    }

    /// Opens a sequence node.
    pub fn sequence(mut self) -> Self {
        self.open(CompositeKind::Sequence);
        self
    }

    /// Opens a selector (fallback) node.
    pub fn selector(mut self) -> Self {
        self.open(CompositeKind::Selector);
        self
    }

    /// Opens a parallel node with the given completion policy.
    pub fn parallel(mut self, policy: ParallelPolicy) -> Self {
        self.open(CompositeKind::Parallel(policy));
        self
    }

    /// Opens an inverter decorator.
    pub fn inverter(mut self) -> Self {
        self.open_unary(UnaryKind::Inverter);
        self
    }

    /// Opens a succeeder decorator, which turns either terminal child status into success.
    pub fn succeeder(mut self) -> Self {
        self.open_unary(UnaryKind::Succeeder);
        self
    }

    /// Opens a decorator that runs its child exactly `times` times.
    pub fn repeat(mut self, times: u32) -> Self {
        self.open_unary(UnaryKind::Repeat(Some(times)));
        self
    }

    /// Opens a decorator that repeats its child until the child fails, then succeeds.
    pub fn repeat_until_failure(mut self) -> Self {
        self.open_unary(UnaryKind::Repeat(None));
        self
    }

    /// Opens a decorator that waits `ticks` ticks after its child finishes before running it again.
    pub fn cooldown(mut self, ticks: u32) -> Self {
        self.open_unary(UnaryKind::Cooldown(ticks));
        self
    }

    /// Opens a decorator that fails if its child is still running after `ticks` ticks.
    pub fn timeout(mut self, ticks: u32) -> Self {
        self.open_unary(UnaryKind::Timeout(ticks));
        self
    }

    /// Adds a condition leaf. Success means true, failure means false.
    pub fn condition(mut self, condition: impl Fn(&C) -> bool + 'static) -> Self {
        self.push(BuildNode::Leaf(Box::new(ConditionLeaf(condition))));
        self
    }

    /// Adds an action leaf.
    pub fn action(mut self, action: impl Fn(&mut C) -> Status + 'static) -> Self {
        self.push(BuildNode::Leaf(Box::new(ActionLeaf(action))));
        self
    }

    /// Adds a custom leaf.
    pub fn leaf(mut self, leaf: impl Leaf<C> + 'static) -> Self {
        self.push(BuildNode::Leaf(Box::new(leaf)));
        self
    }

    /// Closes the current node and attaches it to its parent.
    pub fn end(mut self) -> Self {
        let frame = self.stack.pop().expect("end without an open node");
        let node = match frame {
            Frame::Composite(kind, children) => BuildNode::Composite(kind, children),
            Frame::Unary(kind, child) => {
                BuildNode::Unary(kind, child.expect("decorator needs one child"))
            }
        };
        self.push(node);
        self
    }

    /// Closes every open node and returns the tree.
    pub fn build(mut self) -> BehaviorTree<C> {
        while !self.stack.is_empty() {
            self = self.end();
        }
        let root = self.root.expect("empty behaviour tree");
        let mut nodes = Vec::new();
        let root = compile(root, &mut nodes);
        BehaviorTree { nodes, root }
    }

    fn open(&mut self, kind: CompositeKind) {
        self.stack.push(Frame::Composite(kind, Vec::new()));
    }

    fn open_unary(&mut self, kind: UnaryKind) {
        self.stack.push(Frame::Unary(kind, None));
    }

    fn push(&mut self, node: BuildNode<C>) {
        match self.stack.last_mut() {
            Some(Frame::Composite(_, children)) => children.push(node),
            Some(Frame::Unary(_, child)) => {
                assert!(child.is_none(), "decorator takes exactly one child");
                *child = Some(Box::new(node));
            }
            None => {
                assert!(self.root.is_none(), "behaviour tree already has a root");
                self.root = Some(node);
            }
        }
    }
}

fn compile<C>(node: BuildNode<C>, nodes: &mut Vec<Node<C>>) -> usize {
    match node {
        BuildNode::Leaf(leaf) => {
            let id = nodes.len();
            nodes.push(Node::Leaf(leaf));
            id
        }
        BuildNode::Composite(kind, children) => {
            let children: Vec<usize> = children
                .into_iter()
                .map(|child| compile(child, nodes))
                .collect();
            let id = nodes.len();
            let node = match kind {
                CompositeKind::Sequence => Node::Sequence(children),
                CompositeKind::Selector => Node::Selector(children),
                CompositeKind::Parallel(policy) => Node::Parallel { policy, children },
            };
            nodes.push(node);
            id
        }
        BuildNode::Unary(kind, child) => {
            let child = compile(*child, nodes);
            let id = nodes.len();
            let node = match kind {
                UnaryKind::Inverter => Node::Inverter(child),
                UnaryKind::Succeeder => Node::Succeeder(child),
                UnaryKind::Repeat(times) => Node::Repeat { child, times },
                UnaryKind::Cooldown(ticks) => Node::Cooldown { child, ticks },
                UnaryKind::Timeout(ticks) => Node::Timeout { child, ticks },
            };
            nodes.push(node);
            id
        }
    }
}

impl game::HashState for TreeRuntime {
    fn hash(&self, h: &mut StateHasher) {
        TreeRuntime::hash(self, h);
    }
}
