//! Renderer-independent fighting simulation and reusable game systems.
extern crate self as creator_fighter;
pub mod build_info;
pub mod combat;
pub mod dialogue;
#[cfg(feature = "controllers")]
pub mod gamepad;
pub mod input;
pub mod localization;
pub mod netcode;
#[cfg(feature = "online")]
pub mod online;
pub mod presentation;
pub mod profile;
pub mod replay;
pub mod stages;
pub mod touch;
pub mod training;
pub use combat::*;
