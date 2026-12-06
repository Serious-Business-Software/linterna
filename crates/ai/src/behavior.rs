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

    fn tick_node(&self, _runtime: &mut TreeRuntime, id: usize, ctx: &mut C) -> Status {
        match &self.nodes[id] {
            Node::Leaf(leaf) => leaf.tick(ctx),
        }
    }
}

enum BuildNode<C> {
    Leaf(Box<dyn Leaf<C>>),
}

/// A fluent builder for a [`BehaviorTree`]. Call `end` to close a node, or let `build` close
/// every open node.
pub struct TreeBuilder<C> {
    root: Option<BuildNode<C>>,
}

impl<C> TreeBuilder<C> {
    fn new() -> Self {
        Self { root: None }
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

    /// Closes every open node and returns the tree.
    pub fn build(self) -> BehaviorTree<C> {
        let root = self.root.expect("empty behaviour tree");
        let mut nodes = Vec::new();
        let root = compile(root, &mut nodes);
        BehaviorTree { nodes, root }
    }

    fn push(&mut self, node: BuildNode<C>) {
        assert!(self.root.is_none(), "behaviour tree already has a root");
        self.root = Some(node);
    }
}

fn compile<C>(node: BuildNode<C>, nodes: &mut Vec<Node<C>>) -> usize {
    match node {
        BuildNode::Leaf(leaf) => {
            let id = nodes.len();
            nodes.push(Node::Leaf(leaf));
            id
        }
    }
}
