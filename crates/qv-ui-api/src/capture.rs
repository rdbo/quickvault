// SPDX-License-Identifier: AGPL-3.0-or-later

//! The binary body of in-app capture data (0008 §4, plan 0075). The page's
//! capture script sends what the camera and microphone produce through the
//! one command, as raw bytes after a fixed header, never as JSON:
//!
//! | Bytes | Field |
//! |-------|-------|
//! | 0–3 | `QVC1` |
//! | 4–19 | the capture's token |
//! | 20–23 | sequence number (u32 LE), 0 first |
//! | 24 | [`Op`] |
//! | 25 | track (0 video, 1 audio) |
//! | 26 | flags |
//! | 27 | format, codec or failure code |
//! | 28–35 | time in microseconds (i64 LE) |
//! | 36–39 | `a` (u32 LE) |
//! | 40–43 | `b` (u32 LE) |
//! | 44–47 | zero |
//! | 48– | payload |
//!
//! The whole body stays within [`MAX_REQUEST`], checked before any copy.
use crate::{MAX_REQUEST, UiError};

/// The prefix that marks a capture body (a JSON envelope starts with `{`).
pub const MAGIC: [u8; 4] = *b"QVC1";
/// Header bytes before the payload.
pub const HEADER: usize = 48;
/// The largest payload of one body.
pub const MAX_PAYLOAD: usize = MAX_REQUEST - HEADER;

/// What a capture body carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    /// The camera or microphone is live.
    Live = 1,
    /// Recording or a photo starts; `format` is a [`Format`], `a` the local
    /// time's offset from UTC in minutes plus 1440.
    Begin = 2,
    /// A track's codec (`format`, a [`Codec`]) and size (`a` width or sample
    /// rate, `b` height or channels); the payload is its configuration.
    Track = 3,
    /// A piece of one encoded sample: `time` its timestamp, `a` the whole
    /// sample's size, `b` its duration in microseconds as the engine reports
    /// it (informational: audio timing comes from the codec).
    Sample = 4,
    /// A piece of a JPEG.
    Bytes = 5,
    /// The photo or recording is complete; `time` its length.
    End = 6,
    /// The camera or microphone failed; `format` is a [`Failure`].
    Fail = 7,
}

/// Flags of [`Op::Sample`].
pub mod flags {
    /// A key frame (sync sample).
    pub const KEY: u8 = 1;
    /// The sample's first piece.
    pub const FIRST: u8 = 2;
    /// The sample's last piece.
    pub const LAST: u8 = 4;
    /// [`super::Op::End`]: the recording stopped because the page was hidden.
    pub const HIDDEN: u8 = 8;
}

/// What a capture sends after [`Op::Begin`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// One JPEG in [`Op::Bytes`].
    Jpeg = 1,
    /// Encoded samples: [`Op::Track`], then [`Op::Sample`] (WebCodecs).
    Codecs = 2,
}

/// A track's codec.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Codec {
    /// H.264; the configuration is an `avcC` record.
    H264 = 1,
    /// AAC; the configuration is an AudioSpecificConfig.
    Aac = 2,
    /// Opus; the configuration is an `OpusHead`, or empty.
    Opus = 3,
}

/// Why the camera or microphone failed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    /// The user or the system refused access.
    Denied = 1,
    /// No camera or microphone.
    NoDevice = 2,
    /// Another app holds it.
    Busy = 3,
    /// The web engine cannot record here.
    Unsupported = 4,
    /// It stopped by itself.
    Interrupted = 5,
    /// Anything else.
    Other = 6,
}

impl Failure {
    /// The code's failure; unknown codes are [`Failure::Other`].
    pub fn of(code: u8) -> Self {
        match code {
            1 => Self::Denied,
            2 => Self::NoDevice,
            3 => Self::Busy,
            4 => Self::Unsupported,
            5 => Self::Interrupted,
            _ => Self::Other,
        }
    }
}

/// A decoded header.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Header {
    /// The capture's token.
    pub token: [u8; 16],
    /// Sequence number.
    pub seq: u32,
    /// What it carries.
    pub op: Op,
    /// Track.
    pub track: u8,
    /// Flags.
    pub flags: u8,
    /// Format, codec or failure code.
    pub format: u8,
    /// Time in microseconds.
    pub time: i64,
    /// First value.
    pub a: u32,
    /// Second value.
    pub b: u32,
}

/// Whether `body` is a capture body rather than a JSON envelope.
pub fn is_capture(body: &[u8]) -> bool {
    body.get(..4) == Some(&MAGIC[..])
}

fn u32_at(body: &[u8], at: usize) -> u32 {
    let mut b = [0u8; 4];
    b.copy_from_slice(&body[at..at + 4]);
    u32::from_le_bytes(b)
}

/// Checks and splits a capture body. Over [`MAX_REQUEST`] is `TooLarge`;
/// a short body, a wrong prefix, an unknown operation or a non-zero
/// reserved field is `Malformed`.
pub fn decode(body: &[u8]) -> Result<(Header, &[u8]), UiError> {
    if body.len() > MAX_REQUEST {
        return Err(UiError::TooLarge);
    }
    if body.len() < HEADER || !is_capture(body) || u32_at(body, 44) != 0 {
        return Err(UiError::Malformed);
    }
    let op = match body[24] {
        1 => Op::Live,
        2 => Op::Begin,
        3 => Op::Track,
        4 => Op::Sample,
        5 => Op::Bytes,
        6 => Op::End,
        7 => Op::Fail,
        _ => return Err(UiError::Malformed),
    };
    let mut token = [0u8; 16];
    token.copy_from_slice(&body[4..20]);
    let mut time = [0u8; 8];
    time.copy_from_slice(&body[28..36]);
    let header = Header {
        token,
        seq: u32_at(body, 20),
        op,
        track: body[25],
        flags: body[26],
        format: body[27],
        time: i64::from_le_bytes(time),
        a: u32_at(body, 36),
        b: u32_at(body, 40),
    };
    Ok((header, &body[HEADER..]))
}

/// Encodes a capture body (tests and validation harnesses; the page's
/// script writes the same layout).
pub fn encode(h: &Header, payload: &[u8]) -> Result<Vec<u8>, UiError> {
    if payload.len() > MAX_PAYLOAD {
        return Err(UiError::TooLarge);
    }
    let mut out = Vec::with_capacity(HEADER + payload.len());
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&h.token);
    out.extend_from_slice(&h.seq.to_le_bytes());
    out.extend_from_slice(&[h.op as u8, h.track, h.flags, h.format]);
    out.extend_from_slice(&h.time.to_le_bytes());
    out.extend_from_slice(&h.a.to_le_bytes());
    out.extend_from_slice(&h.b.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(payload);
    Ok(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn header() -> Header {
        Header {
            token: [7; 16],
            seq: 3,
            op: Op::Sample,
            track: 1,
            flags: flags::FIRST | flags::KEY,
            format: 0,
            time: -42,
            a: 1000,
            b: 21_333,
        }
    }

    #[test]
    fn capture_bodies_round_trip() {
        let body = encode(&header(), b"abc").unwrap();
        assert_eq!(body.len(), HEADER + 3);
        assert!(is_capture(&body));
        let (h, payload) = decode(&body).unwrap();
        assert_eq!(h, header());
        assert_eq!(payload, b"abc");
        let full = encode(&header(), &vec![1; MAX_PAYLOAD]).unwrap();
        assert_eq!(full.len(), MAX_REQUEST);
        assert!(decode(&full).is_ok());
    }

    // 0012 §1: Webview exposure
    #[test]
    fn capture_bodies_are_checked_before_use() {
        assert!(matches!(
            encode(&header(), &vec![0; MAX_PAYLOAD + 1]),
            Err(UiError::TooLarge)
        ));
        let mut big = encode(&header(), &vec![0; MAX_PAYLOAD]).unwrap();
        big.push(0);
        assert!(matches!(decode(&big), Err(UiError::TooLarge)));
        let body = encode(&header(), b"").unwrap();
        assert!(matches!(
            decode(&body[..HEADER - 1]),
            Err(UiError::Malformed)
        ));
        let mut wrong = body.clone();
        wrong[0] = b'{';
        assert!(!is_capture(&wrong));
        assert!(matches!(decode(&wrong), Err(UiError::Malformed)));
        for bad_op in [0u8, 8, 255] {
            let mut b = body.clone();
            b[24] = bad_op;
            assert!(matches!(decode(&b), Err(UiError::Malformed)));
        }
        let mut reserved = body.clone();
        reserved[47] = 1;
        assert!(matches!(decode(&reserved), Err(UiError::Malformed)));
        assert_eq!(Failure::of(2), Failure::NoDevice);
        assert_eq!(Failure::of(99), Failure::Other);
    }
}
