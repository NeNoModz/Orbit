//! Orbit-owned renderer core.
//!
//! Independence rule: this crate must never depend on a `jaxe-*` crate, directly or
//! transitively. Anything that talks to the title runtime or to jaxe lives in an outer
//! adapter that depends on this crate, never the other way round.
//!
//! A device-independent frame contract and a planner that
//! turns a [`Frame`] into an ordered [`Plan`] with explicit dependencies. It builds and
//! replays synthetic frames with no GPU and no jaxe code.

#![forbid(unsafe_code)]

pub mod binding;
pub mod contract;
pub mod copy_batch;
pub mod executor;
pub mod packet;
pub mod pipeline;
pub mod plan;
pub mod presentation;
pub mod reconstruction;
pub mod retirement;
pub mod state;
pub mod stream;
pub mod timeline;

pub use contract::{Access, Command, Frame, Queue, ResourceId, Use};
pub use plan::{Plan, PlanError, Step, plan};
