//! Multi-Model Coding Engine foundation.
//!
//! The first milestone owns provider discovery, live model qualification,
//! persistent registry state, capability gating, deterministic routing, and
//! the OpenTUI control surface. Autonomous coding workers are deliberately
//! outside this milestone.

pub mod availability;
pub mod config;
pub mod model;
pub mod providers;
pub mod registry;
pub mod router;
pub mod tui;

pub use model::{
    BenchmarkEvidence, Capability, ModelRecord, ProviderKind, QualificationState, RuntimeState,
    TaskKind,
};
