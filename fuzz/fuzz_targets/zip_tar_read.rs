// SPDX-License-Identifier: AGPL-3.0-or-later

//! Hostile bytes into the archive reader (spec 0012 §1, "Hostile archive
//! attachments"; plan 0089): list, read every file with a small limit, and
//! pass every file through `each`. A refusal is fine; any panic is a
//! finding.

#![no_main]

use std::io::{Cursor, Read};

use libfuzzer_sys::fuzz_target;
use qv_archive::{ArchiveError, Index};

const LIMIT: u64 = 1 << 20;

fuzz_target!(|data: &[u8]| {
    let never = || false;
    let Ok(index) = Index::open(&mut Cursor::new(data), data.len() as u64, &never) else {
        return;
    };
    for i in 0..index.files().len() {
        let _ = index.read(
            &mut Cursor::new(data),
            i,
            &mut std::io::sink(),
            LIMIT,
            &never,
        );
    }
    let _ = index.each::<_, ArchiveError>(&mut Cursor::new(data), LIMIT, &never, &mut |_, r| {
        let _ = std::io::copy(&mut r.take(LIMIT + 1), &mut std::io::sink());
        Ok(())
    });
});
