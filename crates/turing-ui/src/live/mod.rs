//! Real data from `turingd` on Cthulhu (docs/design/CLIENT-API.md §1).
//!
//! - `model`: the snapshot and live messages, mirrored as typed structs with real IDs.
//! - `series_bin`: decoder for `GET /api/runs/<id>/series.bin`.
//! - `client` (native only): fetches over Zed's HTTP stack and listens on `/ws`.

pub mod model;
pub mod series_bin;
#[cfg(not(target_family = "wasm"))]
pub mod client;
#[cfg(not(target_family = "wasm"))]
pub mod check;
