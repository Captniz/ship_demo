use crate::btree::node_traits::{BTAct, OutcomeType};
use crate::btree::outcomes::BTOutcome;

/// A `BTAction` is an action node that represents one or more actions to be executed.
#[derive(Debug)]
pub struct BTAction<X: OutcomeType> {
    behaviour: Vec<X>,
}

impl<X: OutcomeType> BTAct<X> for BTAction<X> {
    fn outcome(&self) -> BTOutcome<X> {
        BTOutcome::EvaluatedAction(Some(self.behaviour.clone()))
    }
}

impl<X: OutcomeType> BTAction<X> {
    /// Creates a new `BTAction` with the provided behaviour.
    #[must_use]
    pub fn new(behaviour: Vec<X>) -> Self {
        BTAction { behaviour }
    }
}
