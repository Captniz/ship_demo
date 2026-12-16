//! This crate contains the Ships implementation and helpers.

#![forbid(unsafe_code)]
#![forbid(clippy::pedantic)]
#![forbid(missing_docs)]

use geometry::Map;
use messages::api::ship::*;
use shiptrait::ship_trait::ShipTrait;

/// This function represents the main thread of the Admiralty and it's operations.
pub fn ship_thread<T: Map + Clone + PartialEq + Send, U: ShipTrait<T>>(
    channel_manager: ShipChannelManager<T>,
    ship: U,
) {
}
