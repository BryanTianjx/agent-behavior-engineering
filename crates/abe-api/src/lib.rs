//! `abe-api` — REST API、认证边界与请求 / 响应 DTO。
//!
//! R1.0 的 REST 服务是核心库的**薄封装**（ABE-ENG-001 §9.2）。
//! 约束（ABE-ENG-001 §5）：**不**把 HTTP 类型渗透进 Domain；
//! API 版本与 IR Schema 版本彼此独立。

#![forbid(unsafe_code)]

pub mod dto;
pub mod routes;

pub use dto::{CreateProjectRequest, JobResponse, ValidationJobResponse};
pub use routes::{router, ApiState};
