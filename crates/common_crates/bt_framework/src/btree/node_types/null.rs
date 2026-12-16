use crate::btree::node_traits::{BTAct, BTFlow, FixedStateType, HardStateType, OutcomeType, VolatileStateType};
use crate::btree::outcomes::BTOutcome;
use crate::status::Status;

/// A `BTNull` is a utility node used to specify the non-used generic in the `BTBranch`.
///
/// **DO NOT USE AS AN ACTUAL NODE**
#[derive(Debug)]
pub struct BTNull {}

impl<X: OutcomeType> BTAct<X> for BTNull {
    fn outcome(&self) -> BTOutcome<X> {
        BTOutcome::EvaluatedAction(None)
    }
}

impl<T: VolatileStateType, U: HardStateType, O: FixedStateType, X: OutcomeType> BTFlow<'_, T, U, O, X> for BTNull {
    #[allow(unused_variables)]
    fn flow(&self, status: &Status<T, U, O>, outcome: BTOutcome<X>) -> BTOutcome<X> {
        BTOutcome::Failure
    }

    fn outcome(&self, _status: &Status<T, U, O>) -> BTOutcome<X> {
        BTOutcome::Failure
    }
}

impl Default for BTNull {
    fn default() -> Self {
        Self::new()
    }
}

impl BTNull {
    /// Creates a new `BTNull` node.
    #[must_use]
    pub fn new() -> Self {
        BTNull {}
    }
}
