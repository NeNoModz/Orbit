//! Orbit-owned renderer core.
//!
//! Independence rule: this crate must never depend on a `jaxe-*` crate, directly or
//! transitively. Anything that talks to the title runtime or to jaxe lives in an outer
//! adapter that depends on this crate, never the other way round.
//!
//! Milestone 1 (this crate today): a device-independent frame contract and a planner that
//! turns a [`Frame`] into an ordered [`Plan`] with explicit dependencies. It builds and
//! replays synthetic frames with no GPU and no jaxe code.

pub mod contract;
pub mod plan;

pub use contract::{Access, Command, Frame, Queue, ResourceId, Use};
pub use plan::{Plan, PlanError, Step, plan};
