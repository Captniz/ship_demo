//! This module contains the prelude for the bt_framework crate, which includes commonly used types and traits.

pub use crate::Brain;
pub use crate::btree::node_traits::*;
pub use crate::btree::node_types::*;
pub use crate::btree::outcomes::BTOutcome;
pub use crate::generate_brain;
pub use crate::status::Status;
#[doc(hidden)]
pub use helper_macros::*;
#[doc(hidden)]
pub mod helper_macros {
    pub use crate::first_node;
    pub use crate::node_diff;

    pub use crate::btact;
    pub use crate::btcond;
    pub use crate::btcond_i;
    pub use crate::btseq;
    pub use crate::btseq_i;
}
