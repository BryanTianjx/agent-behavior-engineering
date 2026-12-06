//! `abe-api` — REST API, authentication boundary, and request / response DTOs.
//!
//! The R1.0 REST service is a **thin wrapper** around the core library (ABE-ENG-001 §9.2).
//! Constraint (ABE-ENG-001 §5): do **not** let HTTP types leak into the Domain;
//! The API version and the IR Schema version are independent of each other.

#![forbid(unsafe_code)]

pub mod dto;
pub mod extract;
pub mod routes;

pub use dto::{CreateProjectRequest, JobResponse, ValidationJobResponse};
pub use extract::{OptionalJson, OptionalJsonRejection};
pub use routes::{router, serve, ApiState};
