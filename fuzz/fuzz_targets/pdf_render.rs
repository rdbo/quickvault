// SPDX-License-Identifier: AGPL-3.0-or-later

//! Hostile bytes into the PDF previewer (spec 0012 §1, "Hostile PDF
//! attachments"; plan 0086): open, then render the first and last exposed
//! pages at the smallest width. A refusal is fine; any panic is a finding
//! (libFuzzer aborts on panic, so the previewer's panic containment does
//! not hide one here).

#![no_main]

use libfuzzer_sys::fuzz_target;
use qv_pdf::{Document, SecretBytes, WIDTH_STEP};

fuzz_target!(|data: &[u8]| {
    let Ok(mut doc) = Document::open(SecretBytes::take_from(&mut data.to_vec())) else {
        return;
    };
    let last = doc.pages().len() - 1;
    let _ = doc.render_png(0, WIDTH_STEP);
    if last != 0 {
        let _ = doc.render_png(last, WIDTH_STEP);
    }
});
