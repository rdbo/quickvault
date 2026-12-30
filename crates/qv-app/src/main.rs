// SPDX-License-Identifier: AGPL-3.0-or-later

//! Shared desktop/mobile entry point.
// Release builds on Windows are GUI programs: no console window opens with the
// app. Debug builds keep the console for panics and diagnostics.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    qv_app::run()
}
