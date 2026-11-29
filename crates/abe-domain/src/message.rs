//! Interaction messages.

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// Message direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageDirection {
    /// Sent.
    Send,
    /// Received.
    Receive,
}

/// Messages between participants (the primary source of the MSC view).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// Message identifier.
    pub message_id: StableId,
    /// Sender.
    pub sender_ref: StableId,
    /// Receiver.
    pub receiver_ref: StableId,
    /// Message direction (relative to the current Actor's perspective).
    pub direction: MessageDirection,
    /// Message name.
    pub name: String,
    /// Message payload description (does not carry sensitive values).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_ref: Option<String>,
    /// Associated state identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_ref: Option<StableId>,
}
