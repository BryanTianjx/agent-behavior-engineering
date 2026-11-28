//! 交互消息。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// 消息方向。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageDirection {
    /// 发出。
    Send,
    /// 接收。
    Receive,
}

/// 参与者之间的消息（MSC 视图的主要来源）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// 消息标识。
    pub message_id: StableId,
    /// 发送方。
    pub sender_ref: StableId,
    /// 接收方。
    pub receiver_ref: StableId,
    /// 消息方向（相对当前 Actor 视角）。
    pub direction: MessageDirection,
    /// 消息名称。
    pub name: String,
    /// 消息载荷描述（不承载敏感值）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_ref: Option<String>,
    /// 关联的状态标识。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_ref: Option<StableId>,
}
