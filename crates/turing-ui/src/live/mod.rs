//! Real data from `turingd` on Cthulhu (docs/design/CLIENT-API.md §1).
//!
//! - `model`: the snapshot and live messages, mirrored as typed structs with real IDs.
//! - `series_bin`: decoder for `GET /api/runs/<id>/series.bin`.
//! - `view`: what the panes show, built from the model (pure, tested without a window).
//! - `client` (native only): fetches over Zed's HTTP stack and listens on `/ws`.
//! - `tailnet`, `hosts` (native only): find the user's devices through Tailscale and keep
//!   one `client::Live` per device that runs `turingd`.

pub mod model;
pub mod series_bin;
pub mod view;
#[cfg(not(target_family = "wasm"))]
pub mod client;
#[cfg(not(target_family = "wasm"))]
pub mod check;
#[cfg(not(target_family = "wasm"))]
pub mod tailnet;
#[cfg(not(target_family = "wasm"))]
pub mod hosts;
