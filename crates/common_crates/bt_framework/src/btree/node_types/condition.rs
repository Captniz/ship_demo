use std::marker::PhantomData;

use crate::btree::node_traits::{BTFlow, BTNode, FixedStateType, HardStateType, OutcomeType, VolatileStateType};
use crate::btree::outcomes::BTOutcome;
use crate::status::Status;

/// A `BTCondition` is a flow node that represents a conditional branch in the behaviour tree.
///
/// It evaluates the condition and evaluates one of the two branches based on the outcome.
#[derive(Debug)]
pub struct BTCondition<
    'a,
    T: VolatileStateType,
    U: HardStateType,
    O: FixedStateType,
    X: OutcomeType,
    F: Fn(&Status<T, U, O>) -> BTOutcome<X>,
    S: BTNode<'a, T, U, O, X>,
    Z: BTNode<'a, T, U, O, X>,
> {
    success_branch: S,
    failure_branch: Z,
    condition: F,
    _marker: PhantomData<(&'a (), T, U, X, O)>,
}

impl<
    'a,
    T: VolatileStateType,
    U: HardStateType,
    X: OutcomeType,
    O: FixedStateType,
    F: Fn(&Status<T, U, O>) -> BTOutcome<X>,
    S: BTNode<'a, T, U, O, X>,
    Z: BTNode<'a, T, U, O, X>,
> BTFlow<'a, T, U, O, X> for BTCondition<'a, T, U, O, X, F, S, Z>
{
    fn flow(&self, status: &Status<T, U, O>, outcome: BTOutcome<X>) -> BTOutcome<X> {
        match outcome {
            BTOutcome::EvaluatedAction(_) => {
                unreachable!("Recieved a Result outcome in a BTCondition, this should never happen")
            }
            BTOutcome::Success => self.success_branch.evaluate(status),
            BTOutcome::Failure => self.failure_branch.evaluate(status),
        }
    }

    fn outcome(&self, status: &Status<T, U, O>) -> BTOutcome<X> {
        (self.condition)(status)
    }
}

impl<
    'a,
    T: VolatileStateType,
    U: HardStateType,
    O: FixedStateType,
    X: OutcomeType,
    F: Fn(&Status<T, U, O>) -> BTOutcome<X>,
    S: BTNode<'a, T, U, O, X>,
    Z: BTNode<'a, T, U, O, X>,
> BTCondition<'a, T, U, O, X, F, S, Z>
{
    /// Creates a new `BTCondition` with the provided condition and branches.
    pub fn new(condition: F, success_branch: S, failure_branch: Z) -> Self {
        BTCondition {
            _marker: PhantomData,
            success_branch,
            failure_branch,
            condition,
        }
    }
}
