// SPDX-License-Identifier: AGPL-3.0-or-later

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use super::*;
use crate::preview::{Kind, sniff};

/// WebKitGTK's WebCodecs output for 1.3 s of its synthetic camera and
/// microphone (tests/fixtures/README.md): H.264 160×120 and AAC 44.1 kHz.
const WEBCODECS: &[u8] = include_bytes!("../tests/fixtures/capture-webcodecs.bin");
/// The writer's output for `WEBCODECS` (golden; also read by player.cjs).
const WRITTEN: &[u8] = include_bytes!("../tests/fixtures/capture-remuxed.mp4");

/// A box tree for checks: (type, body).
fn boxes(b: &[u8]) -> Vec<(String, &[u8])> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < b.len() {
        let size = u32_at(b, at) as usize;
        assert!(size >= 8 && at + size <= b.len(), "box at {at}");
        out.push((
            String::from_utf8_lossy(&b[at + 4..at + 8]).into_owned(),
            &b[at + 8..at + size],
        ));
        at += size;
    }
    out
}
fn find<'a>(b: &'a [u8], path: &[&str]) -> Vec<&'a [u8]> {
    let mut level = vec![b];
    for (depth, name) in path.iter().enumerate() {
        let mut next = Vec::new();
        for body in level {
            // An stsd's entries follow its version, flags and count; a sample
            // entry's boxes follow its fixed fields.
            let skip = match depth.checked_sub(1).map(|d| path[d]) {
                Some("stsd") => 8,
                Some("avc1") => 78,
                Some("mp4a" | "Opus") => 28,
                _ => 0,
            };
            for (k, child) in boxes(&body[skip..]) {
                if k == *name {
                    next.push(child);
                }
            }
        }
        level = next;
    }
    level
}
fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(b[at..at + 4].try_into().unwrap())
}

/// The fixture's records: `QVCF`, then per record op (1 track, 2 sample),
/// track, flags (1 key), codec, time (i64), a, b, length (u32, all LE) and
/// the bytes, as the page sends them in capture bodies.
fn replay(fixture: &[u8]) -> (Encoded, Vec<u8>) {
    assert_eq!(&fixture[..4], b"QVCF");
    let le32 = |at: usize| u32::from_le_bytes(fixture[at..at + 4].try_into().unwrap());
    let mut e = Encoded::default();
    let mut content = Vec::new();
    let mut at = 4;
    while at < fixture.len() {
        let (op, track, flags, codec) = (
            fixture[at],
            fixture[at + 1],
            fixture[at + 2],
            fixture[at + 3],
        );
        let time = i64::from_le_bytes(fixture[at + 4..at + 12].try_into().unwrap());
        let (a, b, len) = (le32(at + 12), le32(at + 16), le32(at + 20) as usize);
        let bytes = &fixture[at + 24..at + 24 + len];
        at += 24 + len;
        if op == 1 {
            let entry = match codec {
                1 => Entry::H264 {
                    width: a as u16,
                    height: b as u16,
                    avcc: bytes.to_vec(),
                },
                2 => Entry::Aac {
                    rate: a,
                    channels: b as u16,
                    asc: bytes.to_vec(),
                },
                _ => panic!("fixture codec"),
            };
            e.track(track, entry).unwrap();
        } else {
            e.sample(
                track,
                time,
                content.len() as u64,
                len as u32,
                flags & 1 != 0,
                bytes,
            )
            .unwrap();
            content.extend_from_slice(bytes);
        }
    }
    (e, content)
}

fn written(fixture: &[u8]) -> (Vec<Track>, Vec<u8>, Vec<u8>) {
    let (e, content) = replay(fixture);
    let tracks = e.finish().unwrap();
    let mut file = header(&tracks, content.len() as u64).unwrap();
    file.extend_from_slice(&content);
    (tracks, content, file)
}

#[test]
fn webkit_webcodecs_output_becomes_a_progressive_mp4() {
    let (tracks, content, file) = written(WEBCODECS);
    let (v, a) = (&tracks[0], &tracks[1]);
    assert_eq!(
        (v.handler, v.samples.len(), v.width, v.height),
        (Handler::Video, 19, 160, 120)
    );
    assert_eq!(
        (a.handler, a.timescale, a.samples.len()),
        (Handler::Audio, 44_100, 56)
    );
    // AAC frames are 1024 samples, whatever the engine's timestamps say.
    assert!(a.samples.iter().all(|s| s.duration == 1024 && s.sync));
    assert!(v.samples[0].sync && v.samples.iter().filter(|s| s.sync).count() >= 2);
    // moov first, complete tables, offsets into this file's mdat.
    let names: Vec<String> = boxes(&file).into_iter().map(|(k, _)| k).collect();
    assert_eq!(names, ["ftyp", "moov", "mdat"]);
    let mdat_body = file.len() - content.len();
    for (t, trak) in tracks.iter().zip(find(&file, &["moov", "trak"])) {
        let stbl = find(trak, &["mdia", "minf", "stbl"])[0];
        assert_eq!(
            u32_at(find(stbl, &["stsz"])[0], 8) as usize,
            t.samples.len()
        );
        let stco = find(stbl, &["stco"])[0];
        assert_eq!(
            u32_at(stco, 8) as usize,
            mdat_body + t.samples[0].offset as usize
        );
    }
    assert_eq!(
        find(&file, &["moov", "trak", "mdia", "minf", "stbl", "stss"]).len(),
        1
    );
    assert_eq!(
        find(
            &file,
            &[
                "moov", "trak", "mdia", "minf", "stbl", "stsd", "avc1", "avcC"
            ]
        )
        .len(),
        1
    );
    assert_eq!(
        find(
            &file,
            &[
                "moov", "trak", "mdia", "minf", "stbl", "stsd", "mp4a", "esds"
            ]
        )
        .len(),
        1
    );
    assert_eq!(sniff(&file), (Kind::Video, "video/mp4"));
    assert_eq!(
        file, WRITTEN,
        "golden MP4 changed (tests/fixtures/README.md)"
    );
}

fn avcc() -> Vec<u8> {
    vec![
        1, 0x4d, 0x40, 0x1f, 0xff, 0xe1, 0, 4, 0x67, 0x4d, 0x40, 0x1f, 1, 0, 2, 0x68, 0xee,
    ]
}

#[test]
fn encoded_samples_become_tables_with_their_timing() {
    let mut e = Encoded::default();
    e.track(
        0,
        Entry::H264 {
            width: 1280,
            height: 720,
            avcc: avcc(),
        },
    )
    .unwrap();
    // AAC-LC, 48 kHz, mono, 1024-sample frames.
    e.track(
        1,
        Entry::Aac {
            rate: 48_000,
            channels: 1,
            asc: vec![0x11, 0x88],
        },
    )
    .unwrap();
    assert_eq!(
        e.track(
            1,
            Entry::Aac {
                rate: 48_000,
                channels: 1,
                asc: vec![0x11, 0x88]
            }
        ),
        Err(Mp4Error::Malformed)
    );
    // Video at 30 fps from 1 s; audio stamped by its own clock (ignored).
    let mut offset = 0;
    for i in 0..30i64 {
        e.sample(0, 1_000_000 + i * 33_333, offset, 100, i % 10 == 0, &[])
            .unwrap();
        offset += 100;
        e.sample(1, 5_000_000 + (i / 2) * 42_666, offset, 10, false, &[0x21])
            .unwrap();
        offset += 10;
    }
    let tracks = e.finish().unwrap();
    let (v, a) = (&tracks[0], &tracks[1]);
    assert_eq!((v.timescale, v.samples.len()), (90_000, 30));
    assert!(
        v.samples[..29]
            .iter()
            .all(|s| (2999..=3000).contains(&s.duration))
    );
    assert_eq!(v.samples.iter().filter(|s| s.sync).count(), 3);
    assert!(v.samples.iter().all(|s| s.cto == 0));
    assert!(
        a.samples
            .iter()
            .all(|s| s.duration == 1024 && s.sync && s.cto == 0)
    );
    let mut file = header(&tracks, offset).unwrap();
    let base = file.len() as u32;
    file.resize(file.len() + offset as usize, 0);
    assert_eq!(sniff(&file).0, Kind::Video);
    // Interleaved samples: one chunk per sample, each at its own offset.
    let stco = find(&file, &["moov", "trak", "mdia", "minf", "stbl", "stco"]);
    assert_eq!(u32_at(stco[0], 4), 30);
    assert_eq!(u32_at(stco[0], 8), base);
    assert_eq!(u32_at(stco[1], 8), base + 100);
    let avc = find(
        &file,
        &[
            "moov", "trak", "mdia", "minf", "stbl", "stsd", "avc1", "avcC",
        ],
    );
    assert_eq!(avc[0], &avcc()[..]);
    // The frame length flag: 960-sample frames.
    let mut e = Encoded::default();
    e.track(
        1,
        Entry::Aac {
            rate: 48_000,
            channels: 1,
            asc: vec![0x11, 0x8c],
        },
    )
    .unwrap();
    e.sample(1, 0, 0, 5, false, &[]).unwrap();
    assert_eq!(e.finish().unwrap()[0].samples[0].duration, 960);
}

#[test]
fn reordered_frames_get_composition_offsets_and_opus_its_own_lengths() {
    let mut e = Encoded::default();
    e.track(
        0,
        Entry::H264 {
            width: 64,
            height: 64,
            avcc: avcc(),
        },
    )
    .unwrap();
    // Decode order I P B B: presented 0, 3, 1, 2 frames of 1/30 s.
    for (i, frame) in [0i64, 3, 1, 2].into_iter().enumerate() {
        e.sample(0, frame * 33_333, i as u64 * 10, 10, i == 0, &[])
            .unwrap();
    }
    let t = e.finish().unwrap().remove(0);
    let cto: Vec<i32> = t.samples.iter().map(|s| s.cto).collect();
    assert_eq!(cto, [0, 6000, -3000, -3000]);
    let mut file = header(&[t], 40).unwrap();
    file.resize(file.len() + 40, 0);
    let ctts = find(&file, &["moov", "trak", "mdia", "minf", "stbl", "ctts"]);
    assert_eq!(ctts[0][0], 1, "negative offsets need ctts version 1");

    // Opus: CELT 20 ms, hybrid 10 ms, three SILK 20 ms frames.
    assert_eq!(
        (
            opus_ticks(&[0xfc]),
            opus_ticks(&[0x60]),
            opus_ticks(&[0x0b, 0x03])
        ),
        (Some(960), Some(480), Some(2880))
    );
    assert_eq!(opus_ticks(&[0x0b, 0x00]), None, "no frames");
    assert_eq!(opus_ticks(&[0x1b, 0x03]), None, "over 120 ms");
    assert_eq!(opus_ticks(&[0x0b]), None, "code 3 without its count");
    let mut e = Encoded::default();
    e.track(1, opus_entry(&[], 1, 48_000).unwrap()).unwrap();
    for (i, toc) in [0xfcu8, 0xfc, 0xf8].into_iter().enumerate() {
        e.sample(1, 0, i as u64 * 5, 5, false, &[toc, 1]).unwrap();
    }
    assert!(matches!(
        e.sample(1, 0, 15, 5, false, &[]),
        Err(Mp4Error::Malformed)
    ));
    let audio = e.finish().unwrap().remove(0);
    assert_eq!(
        audio.samples.iter().map(|s| s.duration).collect::<Vec<_>>(),
        [960, 960, 960]
    );
    let mut file = header(&[audio], 15).unwrap();
    file.resize(file.len() + 15, 0);
    assert_eq!(sniff(&file), (Kind::Audio, "audio/mp4"));
    assert_eq!(
        find(
            &file,
            &[
                "moov", "trak", "mdia", "minf", "stbl", "stsd", "Opus", "dOps"
            ]
        )
        .len(),
        1
    );
}

// 0012 §1: Webview exposure
#[test]
fn encoded_input_is_bounded() {
    let mut e = Encoded::default();
    assert_eq!(
        e.sample(0, 0, 0, 1, true, &[]),
        Err(Mp4Error::Malformed),
        "no track yet"
    );
    assert_eq!(
        e.track(
            1,
            Entry::H264 {
                width: 1,
                height: 1,
                avcc: avcc()
            }
        ),
        Err(Mp4Error::Malformed)
    );
    assert_eq!(
        e.track(
            0,
            Entry::H264 {
                width: 1,
                height: 1,
                avcc: vec![0; 7]
            }
        ),
        Err(Mp4Error::Malformed)
    );
    assert_eq!(
        e.track(
            1,
            Entry::Aac {
                rate: 96_000,
                channels: 1,
                asc: vec![0x11, 0x88]
            }
        ),
        Err(Mp4Error::Malformed)
    );
    // HE-AAC (object type 5) is not a plain AAC frame stream.
    assert_eq!(
        e.track(
            1,
            Entry::Aac {
                rate: 48_000,
                channels: 1,
                asc: vec![0x29, 0x88]
            }
        ),
        Err(Mp4Error::Malformed)
    );
    assert_eq!(
        e.track(
            1,
            Entry::Opus {
                channels: 6,
                pre_skip: 0,
                input_rate: 48_000
            }
        ),
        Err(Mp4Error::Malformed)
    );
    e.track(
        0,
        Entry::H264 {
            width: 1,
            height: 1,
            avcc: avcc(),
        },
    )
    .unwrap();
    assert_eq!(
        e.sample(0, 0, 0, MAX_SAMPLE + 1, true, &[]),
        Err(Mp4Error::TooLarge)
    );
    assert_eq!(e.sample(0, 0, 0, 0, true, &[]), Err(Mp4Error::TooLarge));
    e.sample(0, 0, 0, 1, true, &[]).unwrap();
    assert_eq!(
        e.sample(0, 86_400_000_001, 1, 1, false, &[]),
        Err(Mp4Error::Malformed)
    );
    assert!(matches!(
        opus_entry(b"OpusHead\x01\x02\x38\x01\x80\xbb\0\0\0\0\0", 2, 48_000),
        Ok(Entry::Opus {
            channels: 2,
            pre_skip: 312,
            input_rate: 48_000
        })
    ));
    assert_eq!(
        opus_entry(b"NotOpus", 1, 48_000).err(),
        Some(Mp4Error::Malformed)
    );
    assert!(header(&[], 0).is_err());
    assert!(Encoded::default().finish().is_err(), "nothing recorded");
}

/// Writes the golden MP4 to `QV_CAPTURE_GOLDEN` (tests/fixtures/README.md).
#[test]
#[ignore = "regenerates a fixture"]
fn regenerate_written_golden() {
    let path = std::env::var("QV_CAPTURE_GOLDEN").expect("QV_CAPTURE_GOLDEN");
    std::fs::write(path, written(WEBCODECS).2).unwrap();
}
