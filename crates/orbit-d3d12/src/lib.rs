//! D3D12 stays outside the dependency-free renderer. The initial backend
//! supports a closed synthetic workload, not arbitrary title commands.

#[cfg(any(windows, test))]
mod fixture;

#[cfg(windows)]
mod warp;
#[cfg(windows)]
pub use warp::warp_smoke;
