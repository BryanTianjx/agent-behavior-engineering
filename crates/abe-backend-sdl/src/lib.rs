//! `abe-backend-sdl` — IR ↔ SDL / OpenGEODE 适配与能力声明。
//!
//! SDL 是**状态行为**的主要 Backend。
//! 约束（ABE-ENG-001 §5）：本 crate **不承担** Runtime 状态机执行。

#![forbid(unsafe_code)]

pub mod generator;
pub mod parser;

pub use generator::{SdlBackend, SDL_SUBSET_VERSION};
pub use parser::parse_sdl;
