//! `abe-backend-sdl` — IR ↔ SDL / OpenGEODE adapter and capability declarations.
//!
//! SDL is the primary backend for **state behavior**.
//! Constraint (ABE-ENG-001 §5): this crate **does not perform** runtime state-machine execution.

#![forbid(unsafe_code)]

pub mod generator;
pub mod parser;

pub use generator::{SdlBackend, SDL_SUBSET_VERSION};
pub use parser::parse_sdl;
