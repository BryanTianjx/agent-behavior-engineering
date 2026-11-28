//! 资源声明。

use serde::{Deserialize, Serialize};

use abe_core::StableId;

/// 资源种类。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    /// 只读数据源。
    ReadOnlyData,
    /// 可写数据源。
    MutableData,
    /// 计算资源。
    Compute,
    /// 外部服务。
    Service,
    /// 凭据（只允许引用，不允许内联取值）。
    Credential,
}

/// 行为可访问的资源。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resource {
    /// 资源标识。
    pub resource_id: StableId,
    /// 资源种类。
    pub kind: ResourceKind,
    /// 资源定位（URI 或逻辑名）。
    pub locator: String,
    /// 是否只读。
    pub read_only: bool,
}
