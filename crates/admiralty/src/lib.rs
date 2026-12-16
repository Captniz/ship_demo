//! This crate contains the Admiralty implementation and helpers.

#![forbid(unsafe_code)]
#![forbid(clippy::pedantic)]
#![forbid(missing_docs)]

use geometry::Map;
use messages::api::admiralty::*;

/// This function represents the main thread of the Admiralty and it's operations.
pub fn admiralty_thread<T: Map + Clone + PartialEq + Send>(channel_manager: AdmiraltyChannelManager<T>) {
    
}
