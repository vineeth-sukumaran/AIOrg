//! The OmniForge engine.
//!
//! This crate holds everything that does not need a window: the V-shaped
//! way of working, seats, work packages, knowledge claims, the setup state, the local
//! store and the connectors that start vendor command-line tools.
//!
//! It has no dependency on Tauri, so it can be tested headless and reused by
//! a command-line front end later.

pub mod budget;
pub mod build;
pub mod chat;
pub mod cost;
pub mod engine;
pub mod error;
pub mod frontier;
pub mod github;
pub mod ids;
pub mod interview;
pub mod knowledge;
pub mod lifecycle;
pub mod plan;
pub mod profile;
pub mod repo;
pub mod rolecards;
pub mod scheduler;
pub mod seat;
pub mod setup;
pub mod store;
pub mod time;
pub mod tools;
pub mod work;

pub use engine::Engine;
pub use error::{EngineError, Result};
