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
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
struct NodeRuntime {
    running_child: Option<u32>,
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
        TreeRuntime {
            nodes: vec![NodeRuntime::default(); self.nodes.len()],
        }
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
        }
    }
}

enum CompositeKind {
    Sequence,
    Selector,
    Parallel(ParallelPolicy),
}

enum BuildNode<C> {
    Leaf(Box<dyn Leaf<C>>),
    Composite(CompositeKind, Vec<BuildNode<C>>),
}

enum Frame<C> {
    Composite(CompositeKind, Vec<BuildNode<C>>),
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

    fn push(&mut self, node: BuildNode<C>) {
        match self.stack.last_mut() {
            Some(Frame::Composite(_, children)) => children.push(node),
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
    }
}
