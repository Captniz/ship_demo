use crate::btree::node_traits::{BTAct, OutcomeType};
use crate::btree::outcomes::BTOutcome;

/// A `BTEmpty` is an action node that represents doing nothing.
///
/// Useful to terminate branches that have no action available.
#[derive(Debug)]
pub struct BTEmpty {}

impl<X: OutcomeType> BTAct<X> for BTEmpty {
    fn outcome(&self) -> BTOutcome<X> {
        BTOutcome::EvaluatedAction(None)
    }
}

impl Default for BTEmpty {
    fn default() -> Self {
        Self::new()
    }
}

impl BTEmpty {
    /// Creates a new `BTEmpty` node.
    #[must_use]
    pub fn new() -> Self {
        BTEmpty {}
    }
}
