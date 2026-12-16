//! World status ( inputs for the BT ) definition

use crate::btree::node_traits::{FixedStateType, HardStateType, VolatileStateType};

/// A structure that contains the current status of the world, divided in volatile and hard states.
///
/// ---
///
/// The status **HAS TO BE OWNED OUTSIDE OF THE BRAIN STRUCT**
///
/// ---
///
/// **Altough any structure will work, it's advised to use a structure containing only u32 fields.**
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Status<T: VolatileStateType, U: HardStateType, O: FixedStateType> {
    /// Volatile states are values that change frequently and should not trigger a behaviour re-evaluation
    volatile_states: T,

    /// Hard states trigger a behaviour re-evaluation when changed
    hard_states: U,

    /// Fixed states are values that do not change and should not trigger a behaviour re-evaluation
    fixed_states: O,
}

impl<T: VolatileStateType, U: HardStateType, O: FixedStateType> Status<T, U, O> {
    /// Creates a new Status with the provided volatile and hard states.
    pub fn new(volatile_states: T, hard_states: U, fixed_states: O) -> Self {
        Status {
            volatile_states,
            hard_states,
            fixed_states,
        }
    }

    /// Returns a reference to the volatile states
    pub fn getref_volatile_states(&self) -> &T {
        &self.volatile_states
    }

    /// Returns a reference to the hard states
    pub fn getref_hard_states(&self) -> &U {
        &self.hard_states
    }

    /// Returns a reference to the fixed states
    pub fn getref_fixed_states(&self) -> &O {
        &self.fixed_states
    }

    /// Updates the volatile states with the provided new set.
    ///
    /// **PREFER TO USE THE METHOD PROVIDED BY `Brain`**
    pub fn update_volatile_states(&mut self, new_volatile_states: T) {
        self.volatile_states = new_volatile_states;
    }
    /// Updates the hard states with the provided new set.
    ///
    /// **PREFER TO USE THE METHOD PROVIDED BY `Brain`**
    pub fn update_hard_states(&mut self, new_hard_states: U) {
        self.hard_states = new_hard_states;
    }
}

impl<T: VolatileStateType + Default, U: HardStateType + Default, O: FixedStateType>
    Status<T, U, O>
{
    /// Creates a new Status with default values for the volatile and hard states and the provided fixed states.
    pub fn from_fixed_states(fixed_states: O) -> Self {
        Status {
            volatile_states: T::default(),
            hard_states: U::default(),
            fixed_states,
        }
    }
}

impl<T: VolatileStateType + Default, U: HardStateType, O: FixedStateType + Default>
    Status<T, U, O>
{
    /// Creates a new Status with default values for the volatile states and the provided hard states.
    pub fn from_hard_states(hard_states: U) -> Self {
        Status {
            volatile_states: T::default(),
            hard_states,
            fixed_states: O::default(),
        }
    }
}

impl<T: VolatileStateType, U: HardStateType + Default, O: FixedStateType + Default>
    Status<T, U, O>
{
    /// Creates a new Status with default values for the hard states and the provided volatile states.
    pub fn from_volatile_states(volatile_states: T) -> Self {
        Status {
            volatile_states,
            hard_states: U::default(),
            fixed_states: O::default(),
        }
    }
}

impl<T: VolatileStateType + Default, U: HardStateType + Default, O: FixedStateType + Default>
    Default for Status<T, U, O>
{
    /// Creates a new Status with default values for the hard states and the provided volatile states.
    fn default() -> Self {
        Status {
            volatile_states: T::default(),
            hard_states: U::default(),
            fixed_states: O::default(),
        }
    }
}
