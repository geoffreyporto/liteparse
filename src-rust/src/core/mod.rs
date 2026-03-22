//! Core module for LiteParse Rust.
//!
//! Core types, configuration, and error handling for LiteParse.
//! Contains fundamental types, configuration, and error handling
//! used throughout the processing pipeline.
//!
//! # Architecture
//!
//! This module belongs to the Domain Layer in Clean Architecture.
//! It should not depend on infrastructure concerns.

pub mod config;
pub mod errors;
pub mod types;

// Re-export commonly used types for convenience
pub use config::{ConfigBuilder, FileConfig};
pub use errors::{CoreError, CoreResult};
pub use types::*;
