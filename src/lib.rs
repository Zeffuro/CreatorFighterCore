//! Headless, fixed-step 2D fighting simulation and rollback.
pub mod build_info;
pub mod combat;
pub mod netcode;
pub mod replay;
pub use combat::*;
