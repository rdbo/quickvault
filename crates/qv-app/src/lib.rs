// SPDX-License-Identifier: AGPL-3.0-or-later

//! Shared Android/Linux app, using core as its only vault boundary.
#[cfg(all(feature = "ui", target_os = "android"))]
mod android;
pub mod archive;
pub mod autofill;
pub mod board;
pub mod boards;
// The page bridge feeds and shows captures (plan 0075); tests drive it headlessly.
mod board_views;
#[cfg(feature = "desktop")]
mod bridge;
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
pub mod capture;
pub mod controller;
mod documents;
pub mod editor;
#[cfg(test)]
mod editor_tests;
mod file_ops;
pub mod files;
pub mod lan;
#[cfg(test)]
mod lan_tests;
mod last_view;
mod meter;
#[cfg_attr(not(feature = "desktop"), allow(dead_code))]
mod mp4;
mod note_ops;
pub mod notes;
mod ops;
mod task_ops;
// Native UI read workers are exercised headlessly in tests, but unused in the headless library.
#[cfg_attr(not(feature = "ui"), allow(dead_code))]
mod page_read;
#[cfg(all(feature = "ui", target_os = "linux"))]
pub mod picker;
pub mod prefs;
pub mod preview;
pub mod qr;
pub mod spaces;
pub mod tasks;
mod thumbs;
#[cfg(feature = "fixture")]
mod validation_media;
pub mod vaults;
pub mod views;
pub mod workspace;
#[cfg(test)]
mod workspace_tests;
#[cfg(feature = "desktop")]
pub use bridge::run;

/// A record ID as 32 lowercase hex digits.
pub(crate) fn setup_hex(id: &qv_core::RecordId) -> String {
    use std::fmt::Write as _;
    id.0.iter().fold(String::with_capacity(32), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

#[cfg(feature = "validation")]
pub use bridge::{run_boundary, run_flow_fixture, run_preview};
