//! This module defines the traits and structures for nodes in a behaviour tree. It includes the generic node trait `BTNode`, as well as specific traits for action nodes (`BTAct`) and flow nodes (`BTFlow`). The `BTBranch` enum represents a general node in the behaviour tree that can either be an action or a flow.
use crate::btree::node_types::BTNull;
use crate::btree::outcomes::BTOutcome;
use crate::status::Status;
use std::fmt::Debug;
use std::marker::PhantomData;

/// The generic node trait for behaviour tree nodes. It defines the basic structure and behavior of a node in the tree.
pub trait BTNode<'a, T: VolatileStateType, U: HardStateType, O: FixedStateType, X: OutcomeType> {
    /// Evaluate the node and return its outcome.
    fn evaluate(&self, status: &Status<T, U, O>) -> BTOutcome<X>;
}

/// A trait for action nodes in a behaviour tree. Action nodes represent the final behaviours chosen by the tree..
pub trait BTAct<X> {
    /// The outcome in action nodes represents the result of the action performed by the node.
    fn outcome(&self) -> BTOutcome<X>;
}

/// A trait for flow nodes in a behaviour tree. Flow nodes represent the decision-making process of the tree, determining which branch to take based on the outcome of the current node.
pub trait BTFlow<'a, T: VolatileStateType, U: HardStateType, O: FixedStateType, X: OutcomeType> {
    /// The flow function is responsible for determining the next node to evaluate based on the outcome of the current node.
    ///
    /// It determines the branch that is chosen.
    fn flow(&self, status: &Status<T, U, O>, condition_outcome: BTOutcome<X>) -> BTOutcome<X>;

    /// The outcome in flow nodes represents the result of the condition check, which is used to determine which branch to take.
    fn outcome(&self, status: &Status<T, U, O>) -> BTOutcome<X>;
}

/// A `BTBranch` is a general node in a behaviour tree that can either be an action or a flow.
#[derive(Debug)]
pub enum BTBranch<
    'a,
    M: BTAct<X>,
    N: BTFlow<'a, T, U, O, X>,
    T: VolatileStateType,
    U: HardStateType,
    O: FixedStateType,
    X: OutcomeType,
> {
    /// An action node that represents a behaviour.
    Action(M, PhantomData<(&'a (), X, T, U, O)>),
    /// A flow node that represents a decision-making process in the behaviour tree.
    Flow(N, PhantomData<(&'a (), X, T, U, O)>),
}

impl<
    'a,
    N: BTFlow<'a, T, U, O, X>,
    T: VolatileStateType,
    U: HardStateType,
    O: FixedStateType,
    X: OutcomeType,
> BTBranch<'a, BTNull, N, T, U, O, X>
{
    /// Create a new `BTBranch` with a flow node.
    ///
    /// It's advised to use this function instead of manually creating a branch and node
    pub fn new_flow(node: N) -> Self {
        BTBranch::<'a, BTNull, N, T, U, O, X>::Flow(node, PhantomData)
    }
}

impl<'a, M: BTAct<X>, T: VolatileStateType, U: HardStateType, O: FixedStateType, X: OutcomeType>
    BTBranch<'a, M, BTNull, T, U, O, X>
{
    /// Create a new `BTBranch` with an action node.
    ///
    /// It's advised to use this function instead of manually creating a branch and node
    pub fn new_action(node: M) -> Self {
        BTBranch::<'a, M, BTNull, T, U, O, X>::Action(node, PhantomData)
    }
}

impl<
    'a,
    M: BTAct<X>,
    N: BTFlow<'a, T, U, O, X>,
    T: VolatileStateType,
    U: HardStateType,
    O: FixedStateType,
    X: OutcomeType,
> BTNode<'a, T, U, O, X> for BTBranch<'a, M, N, T, U, O, X>
{
    /// Evaluate the node and return its outcome.
    fn evaluate(&self, status: &Status<T, U, O>) -> BTOutcome<X> {
        match self {
            BTBranch::Action(node, _) => node.outcome(),
            BTBranch::Flow(node, _) => {
                let outcome = node.outcome(status);
                node.flow(status, outcome)
            }
        }
    }
}

/// A trait for hard state types in a behaviour tree.
pub trait HardStateType: PartialEq {}

impl<T: PartialEq> HardStateType for T {}

/// A trait for volatile state types in a behaviour tree.
pub trait VolatileStateType: PartialEq {}

impl<T: PartialEq> VolatileStateType for T {}

/// A trait for fixed state types in a behaviour tree.
pub trait FixedStateType: PartialEq {}

impl<T: PartialEq> FixedStateType for T {}

/// A trait for outcomes in a behaviour tree.
pub trait OutcomeType: Clone + PartialEq {}

impl<T: Clone + PartialEq> OutcomeType for T {}
