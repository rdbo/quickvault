// SPDX-License-Identifier: AGPL-3.0-or-later

//! MP4 for in-app captures (0003 §6.5, plan 0075): a progressive MP4
//! (`moov` first, complete sample tables) written from the samples WebCodecs
//! encoders produce. Samples are copied, never decoded or re-encoded.
//!
//! The content (the samples, in the order they arrived) is held elsewhere
//! (`qv_core::SealedBuffer`); here a [`Sample`] is its place in that content.
//! The written file is [`header`] followed by the content as the `mdat`
//! payload. Audio timing comes from the codec (AAC frames of 1024 or 960
//! samples, each Opus packet's own duration), not from engine timestamps,
//! which WebKitGTK gets wrong (WEBKIT.md W16).

/// Most samples in one capture (the player's bound, `player.js`).
pub(crate) const MAX_SAMPLES: usize = 1 << 21;
/// Largest encoded sample.
pub(crate) const MAX_SAMPLE: u32 = 8 << 20;
/// Largest codec configuration or copied sample entry.
pub(crate) const MAX_CONFIG: usize = 64 << 10;

/// Encoded input is not a capture this writer accepts, or exceeds a bound.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mp4Error {
    /// Malformed or unsupported structure.
    Malformed,
    /// A bound of 0003 §6.5 would be exceeded.
    TooLarge,
}

/// What a track carries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Handler {
    Video,
    Audio,
}

/// A track's sample description.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Entry {
    /// H.264 with its `avcC` record.
    H264 {
        width: u16,
        height: u16,
        avcc: Vec<u8>,
    },
    /// AAC with its AudioSpecificConfig.
    Aac {
        rate: u32,
        channels: u16,
        asc: Vec<u8>,
    },
    /// Opus.
    Opus {
        channels: u16,
        pre_skip: u16,
        input_rate: u32,
    },
}

/// One encoded sample: its place in the content and its timing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Sample {
    /// Offset in the content.
    pub(crate) offset: u64,
    pub(crate) size: u32,
    /// Decode duration in the track's timescale.
    pub(crate) duration: u32,
    /// Presentation minus decode time.
    pub(crate) cto: i32,
    pub(crate) sync: bool,
}

/// A track of the written file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Track {
    pub(crate) handler: Handler,
    pub(crate) timescale: u32,
    pub(crate) width: u16,
    pub(crate) height: u16,
    pub(crate) entry: Entry,
    pub(crate) samples: Vec<Sample>,
}

impl Track {
    fn duration(&self) -> u64 {
        self.samples.iter().map(|s| u64::from(s.duration)).sum()
    }
}

// ---- Writing -------------------------------------------------------------

/// Writes boxes into a buffer, patching each box's size when it ends.
struct W(Vec<u8>);
impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    fn bytes(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v);
    }
    fn zeros(&mut self, n: usize) {
        self.0.resize(self.0.len() + n, 0);
    }
    fn bx(
        &mut self,
        kind: &[u8; 4],
        body: impl FnOnce(&mut Self) -> Result<(), Mp4Error>,
    ) -> Result<(), Mp4Error> {
        let start = self.0.len();
        self.u32(0);
        self.bytes(kind);
        body(self)?;
        let size = u32::try_from(self.0.len() - start).map_err(|_| Mp4Error::TooLarge)?;
        self.0[start..start + 4].copy_from_slice(&size.to_be_bytes());
        Ok(())
    }
    fn full(
        &mut self,
        kind: &[u8; 4],
        version: u8,
        flags: u32,
        body: impl FnOnce(&mut Self) -> Result<(), Mp4Error>,
    ) -> Result<(), Mp4Error> {
        self.bx(kind, |w| {
            w.u32(u32::from(version) << 24 | (flags & 0x00ff_ffff));
            body(w)
        })
    }
    fn matrix(&mut self) {
        for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
            self.u32(v);
        }
    }
}

/// Converts `ticks` of `from` to `to`, rounding up (durations never shrink to 0).
fn rescale(ticks: u64, from: u32, to: u32) -> u64 {
    if from == 0 {
        return 0;
    }
    let n = u128::from(ticks) * u128::from(to);
    u64::try_from(n.div_ceil(u128::from(from))).unwrap_or(u64::MAX)
}

const MOVIE_TIMESCALE: u32 = 1000;

/// The bytes before the content: `ftyp`, `moov` and the `mdat` header, for
/// `content` bytes of samples that follow as the `mdat` payload.
pub(crate) fn header(tracks: &[Track], content: u64) -> Result<Vec<u8>, Mp4Error> {
    if tracks.is_empty() || tracks.len() > 2 {
        return Err(Mp4Error::Malformed);
    }
    let video = tracks.iter().any(|t| t.handler == Handler::Video);
    let mut ftyp = W(Vec::new());
    ftyp.bx(b"ftyp", |w| {
        if video {
            w.bytes(b"isom");
            w.u32(0x200);
            w.bytes(b"isomiso2avc1mp41");
        } else {
            // Audio only: the brand the preview reads as audio (0003 §6.4).
            w.bytes(b"M4A ");
            w.u32(0);
            w.bytes(b"M4A isomiso2mp41");
        }
        Ok(())
    })?;
    let wide = content > u64::from(u32::MAX) - (1 << 24);
    let mdat_head: u64 = if wide { 16 } else { 8 };
    // The moov's size does not depend on the offsets in it: measure, then
    // write it again with the content's real place.
    let probe = moov(tracks, 0, wide)?;
    let base = ftyp.0.len() as u64 + probe.len() as u64 + mdat_head;
    let moov = moov(tracks, base, wide)?;
    if moov.len() != probe.len() {
        return Err(Mp4Error::Malformed);
    }
    let mut out = ftyp.0;
    out.extend_from_slice(&moov);
    if wide {
        out.extend_from_slice(&1u32.to_be_bytes());
        out.extend_from_slice(b"mdat");
        out.extend_from_slice(&(content + 16).to_be_bytes());
    } else {
        let size = u32::try_from(content + 8).map_err(|_| Mp4Error::TooLarge)?;
        out.extend_from_slice(&size.to_be_bytes());
        out.extend_from_slice(b"mdat");
    }
    Ok(out)
}

fn moov(tracks: &[Track], base: u64, wide: bool) -> Result<Vec<u8>, Mp4Error> {
    let movie_duration = tracks
        .iter()
        .map(|t| rescale(t.duration(), t.timescale, MOVIE_TIMESCALE))
        .max()
        .unwrap_or(0);
    let movie_duration = u32::try_from(movie_duration).map_err(|_| Mp4Error::TooLarge)?;
    let mut w = W(Vec::new());
    w.bx(b"moov", |w| {
        // No creation or modification times: nothing about when or where.
        w.full(b"mvhd", 0, 0, |w| {
            w.u32(0);
            w.u32(0);
            w.u32(MOVIE_TIMESCALE);
            w.u32(movie_duration);
            w.u32(0x0001_0000);
            w.u16(0x0100);
            w.zeros(10);
            w.matrix();
            w.zeros(24);
            w.u32(tracks.len() as u32 + 1);
            Ok(())
        })?;
        for (i, t) in tracks.iter().enumerate() {
            trak(w, t, i as u32 + 1, base, wide)?;
        }
        Ok(())
    })?;
    Ok(w.0)
}

fn trak(w: &mut W, t: &Track, id: u32, base: u64, wide: bool) -> Result<(), Mp4Error> {
    if t.timescale == 0 || t.samples.is_empty() {
        return Err(Mp4Error::Malformed);
    }
    let media = t.duration();
    let total = u32::try_from(rescale(media, t.timescale, MOVIE_TIMESCALE))
        .map_err(|_| Mp4Error::TooLarge)?;
    let audio = t.handler == Handler::Audio;
    w.bx(b"trak", |w| {
        w.full(b"tkhd", 0, 3, |w| {
            w.u32(0);
            w.u32(0);
            w.u32(id);
            w.u32(0);
            w.u32(total);
            w.zeros(8);
            w.u16(0);
            w.u16(0);
            w.u16(if audio { 0x0100 } else { 0 });
            w.u16(0);
            w.matrix();
            w.u32(u32::from(t.width) << 16);
            w.u32(u32::from(t.height) << 16);
            Ok(())
        })?;
        w.bx(b"mdia", |w| {
            let long = u32::try_from(media).is_err();
            w.full(b"mdhd", u8::from(long), 0, |w| {
                if long {
                    w.u64(0);
                    w.u64(0);
                    w.u32(t.timescale);
                    w.u64(media);
                } else {
                    w.u32(0);
                    w.u32(0);
                    w.u32(t.timescale);
                    w.u32(media as u32);
                }
                // "und"
                w.u16(0x55c4);
                w.u16(0);
                Ok(())
            })?;
            w.full(b"hdlr", 0, 0, |w| {
                w.u32(0);
                w.bytes(if audio { b"soun" } else { b"vide" });
                w.zeros(12);
                w.bytes(if audio {
                    b"SoundHandler\0"
                } else {
                    b"VideoHandler\0"
                });
                Ok(())
            })?;
            w.bx(b"minf", |w| {
                if audio {
                    w.full(b"smhd", 0, 0, |w| {
                        w.u32(0);
                        Ok(())
                    })?;
                } else {
                    w.full(b"vmhd", 0, 1, |w| {
                        w.zeros(8);
                        Ok(())
                    })?;
                }
                w.bx(b"dinf", |w| {
                    w.full(b"dref", 0, 0, |w| {
                        w.u32(1);
                        w.full(b"url ", 0, 1, |_| Ok(()))
                    })
                })?;
                stbl(w, t, base, wide)
            })
        })
    })
}

fn stbl(w: &mut W, t: &Track, base: u64, wide: bool) -> Result<(), Mp4Error> {
    let s = &t.samples;
    w.bx(b"stbl", |w| {
        w.full(b"stsd", 0, 0, |w| {
            w.u32(1);
            entry(w, &t.entry)
        })?;
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for x in s {
            match runs.last_mut() {
                Some((n, d)) if *d == x.duration => *n += 1,
                _ => runs.push((1, x.duration)),
            }
        }
        w.full(b"stts", 0, 0, |w| {
            w.u32(runs.len() as u32);
            for (n, d) in &runs {
                w.u32(*n);
                w.u32(*d);
            }
            Ok(())
        })?;
        if s.iter().any(|x| x.cto != 0) {
            let mut ctts: Vec<(u32, i32)> = Vec::new();
            for x in s {
                match ctts.last_mut() {
                    Some((n, c)) if *c == x.cto => *n += 1,
                    _ => ctts.push((1, x.cto)),
                }
            }
            let signed = s.iter().any(|x| x.cto < 0);
            w.full(b"ctts", u8::from(signed), 0, |w| {
                w.u32(ctts.len() as u32);
                for (n, c) in &ctts {
                    w.u32(*n);
                    w.i32(*c);
                }
                Ok(())
            })?;
        }
        if t.handler == Handler::Video && s.iter().any(|x| !x.sync) {
            let sync: Vec<u32> = (1..=s.len() as u32)
                .filter(|&i| s[i as usize - 1].sync)
                .collect();
            w.full(b"stss", 0, 0, |w| {
                w.u32(sync.len() as u32);
                for i in &sync {
                    w.u32(*i);
                }
                Ok(())
            })?;
        }
        w.full(b"stsz", 0, 0, |w| {
            w.u32(0);
            w.u32(s.len() as u32);
            for x in s {
                w.u32(x.size);
            }
            Ok(())
        })?;
        // A chunk is a run of this track's samples that lie together.
        let mut chunks: Vec<(u64, u32)> = Vec::new();
        let mut end = None;
        for x in s {
            match chunks.last_mut() {
                Some((_, n)) if end == Some(x.offset) => *n += 1,
                _ => chunks.push((x.offset, 1)),
            }
            end = Some(x.offset + u64::from(x.size));
        }
        let mut stsc: Vec<(u32, u32)> = Vec::new();
        for (i, (_, n)) in chunks.iter().enumerate() {
            if stsc.last().is_none_or(|(_, last)| last != n) {
                stsc.push((i as u32 + 1, *n));
            }
        }
        w.full(b"stsc", 0, 0, |w| {
            w.u32(stsc.len() as u32);
            for (first, n) in &stsc {
                w.u32(*first);
                w.u32(*n);
                w.u32(1);
            }
            Ok(())
        })?;
        if wide {
            w.full(b"co64", 0, 0, |w| {
                w.u32(chunks.len() as u32);
                for (offset, _) in &chunks {
                    w.u64(base + offset);
                }
                Ok(())
            })
        } else {
            w.full(b"stco", 0, 0, |w| {
                w.u32(chunks.len() as u32);
                for (offset, _) in &chunks {
                    w.u32(u32::try_from(base + offset).map_err(|_| Mp4Error::TooLarge)?);
                }
                Ok(())
            })
        }
    })
}

fn descriptor(w: &mut W, tag: u8, body: &[u8]) -> Result<(), Mp4Error> {
    if body.len() >= 1 << 28 {
        return Err(Mp4Error::TooLarge);
    }
    w.u8(tag);
    let n = body.len() as u32;
    for shift in [21u32, 14, 7] {
        w.u8(0x80 | ((n >> shift) & 0x7f) as u8);
    }
    w.u8((n & 0x7f) as u8);
    w.bytes(body);
    Ok(())
}

fn audio_entry(w: &mut W, channels: u16, rate: u32) -> Result<(), Mp4Error> {
    if !(1..=2).contains(&channels) || rate == 0 || rate > 0xffff {
        return Err(Mp4Error::Malformed);
    }
    w.zeros(6);
    w.u16(1);
    w.zeros(8);
    w.u16(channels);
    w.u16(16);
    w.u16(0);
    w.u16(0);
    w.u32(rate << 16);
    Ok(())
}

fn entry(w: &mut W, e: &Entry) -> Result<(), Mp4Error> {
    match e {
        Entry::H264 {
            width,
            height,
            avcc,
        } => w.bx(b"avc1", |w| {
            w.zeros(6);
            w.u16(1);
            w.zeros(16);
            w.u16(*width);
            w.u16(*height);
            w.u32(0x0048_0000);
            w.u32(0x0048_0000);
            w.u32(0);
            w.u16(1);
            w.zeros(32);
            w.u16(0x0018);
            w.u16(0xffff);
            w.bx(b"avcC", |w| {
                w.bytes(avcc);
                Ok(())
            })
        }),
        Entry::Aac {
            rate,
            channels,
            asc,
        } => w.bx(b"mp4a", |w| {
            audio_entry(w, *channels, *rate)?;
            w.full(b"esds", 0, 0, |w| {
                let mut dsi = W(Vec::new());
                descriptor(&mut dsi, 5, asc)?;
                let mut dcd = W(Vec::new());
                dcd.u8(0x40);
                dcd.u8(0x15);
                dcd.zeros(3);
                dcd.u32(0);
                dcd.u32(0);
                dcd.bytes(&dsi.0);
                let mut es = W(Vec::new());
                es.u16(0);
                es.u8(0);
                descriptor(&mut es, 4, &dcd.0)?;
                descriptor(&mut es, 6, &[2])?;
                descriptor(w, 3, &es.0)
            })
        }),
        Entry::Opus {
            channels,
            pre_skip,
            input_rate,
        } => w.bx(b"Opus", |w| {
            audio_entry(w, *channels, 48_000)?;
            w.bx(b"dOps", |w| {
                w.u8(0);
                w.u8(*channels as u8);
                w.u16(*pre_skip);
                w.u32(*input_rate);
                w.u16(0);
                w.u8(0);
                Ok(())
            })
        }),
    }
}

// ---- Encoded samples (WebCodecs) -----------------------------------------

/// One sample as the page reported it.
struct Coded {
    /// Presentation time in microseconds (video).
    pts: i64,
    /// Decode duration in the track's timescale (audio, from the codec).
    ticks: u32,
    offset: u64,
    size: u32,
    key: bool,
}

/// How a track's sample durations are known.
#[derive(Clone, Copy)]
enum Timing {
    /// From presentation timestamps (video).
    Stamps,
    /// Every AAC frame has the same length.
    Frames(u32),
    /// Each Opus packet states its own (RFC 6716 §3.1).
    Opus,
}

struct CodedTrack {
    handler: Handler,
    timescale: u32,
    width: u16,
    height: u16,
    entry: Entry,
    timing: Timing,
    samples: Vec<Coded>,
}

/// An AAC frame's length in samples from its AudioSpecificConfig
/// (ISO/IEC 14496-3 §1.6.2.1, §4.4.1): 1024, or 960 with the frame length
/// flag. Only AAC Main, LC and LTP.
fn aac_frame_len(asc: &[u8]) -> Option<u32> {
    let bit = |n: usize| -> Option<u32> { asc.get(n / 8).map(|b| u32::from(b >> (7 - n % 8) & 1)) };
    let bits = |at: &mut usize, n: usize| -> Option<u32> {
        let mut v = 0;
        for _ in 0..n {
            v = v << 1 | bit(*at)?;
            *at += 1;
        }
        Some(v)
    };
    let mut at = 0;
    let object = bits(&mut at, 5)?;
    if !matches!(object, 1 | 2 | 4) {
        return None;
    }
    if bits(&mut at, 4)? == 15 {
        bits(&mut at, 24)?;
    }
    bits(&mut at, 4)?;
    Some(if bits(&mut at, 1)? == 1 { 960 } else { 1024 })
}

/// An Opus packet's duration in 48 kHz samples from its first bytes
/// (RFC 6716 §3.1): at most 120 ms.
pub(crate) fn opus_ticks(head: &[u8]) -> Option<u32> {
    let toc = *head.first()?;
    let config = u32::from(toc >> 3);
    let frame = match config {
        0..=11 => [480, 960, 1920, 2880][(config % 4) as usize],
        12..=15 => [480, 960][(config % 2) as usize],
        _ => [120, 240, 480, 960][(config % 4) as usize],
    };
    let frames = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => u32::from(*head.get(1)? & 0x3f),
    };
    let ticks = frame * frames;
    (frames > 0 && ticks <= 5760).then_some(ticks)
}

/// Tracks from encoded samples, as WebCodecs encoders give them: track 0
/// video, track 1 audio, each declared once.
#[derive(Default)]
pub(crate) struct Encoded {
    tracks: [Option<CodedTrack>; 2],
    samples: usize,
}

impl Encoded {
    /// Declares track `index`.
    pub(crate) fn track(&mut self, index: u8, entry: Entry) -> Result<(), Mp4Error> {
        let (handler, timescale, width, height, timing) = match (&entry, index) {
            (
                Entry::H264 {
                    width,
                    height,
                    avcc,
                },
                0,
            ) => {
                // An avcC record: version 1, then profile, compatibility, level.
                if avcc.len() < 7
                    || avcc.len() > MAX_CONFIG
                    || avcc[0] != 1
                    || *width == 0
                    || *height == 0
                {
                    return Err(Mp4Error::Malformed);
                }
                (Handler::Video, 90_000, *width, *height, Timing::Stamps)
            }
            (
                Entry::Aac {
                    rate,
                    channels,
                    asc,
                },
                1,
            ) => {
                if asc.len() < 2
                    || asc.len() > 64
                    || !(8_000..=48_000).contains(rate)
                    || !(1..=2).contains(channels)
                {
                    return Err(Mp4Error::Malformed);
                }
                let frame = aac_frame_len(asc).ok_or(Mp4Error::Malformed)?;
                (Handler::Audio, *rate, 0, 0, Timing::Frames(frame))
            }
            (Entry::Opus { channels, .. }, 1) => {
                if !(1..=2).contains(channels) {
                    return Err(Mp4Error::Malformed);
                }
                (Handler::Audio, 48_000, 0, 0, Timing::Opus)
            }
            _ => return Err(Mp4Error::Malformed),
        };
        let slot = &mut self.tracks[usize::from(index)];
        if slot.is_some() {
            return Err(Mp4Error::Malformed);
        }
        *slot = Some(CodedTrack {
            handler,
            timescale,
            width,
            height,
            entry,
            timing,
            samples: Vec::new(),
        });
        Ok(())
    }

    /// Adds a complete sample of track `index` at `offset` in the content;
    /// `head` is its first bytes (an Opus packet's duration is there).
    pub(crate) fn sample(
        &mut self,
        index: u8,
        pts: i64,
        offset: u64,
        size: u32,
        key: bool,
        head: &[u8],
    ) -> Result<(), Mp4Error> {
        let track = self
            .tracks
            .get_mut(usize::from(index))
            .and_then(Option::as_mut)
            .ok_or(Mp4Error::Malformed)?;
        if size == 0 || size > MAX_SAMPLE {
            return Err(Mp4Error::TooLarge);
        }
        // Timestamps within a day of the first: anything else is garbage.
        if let Some(first) = track.samples.first()
            && pts.abs_diff(first.pts) > 86_400_000_000
        {
            return Err(Mp4Error::Malformed);
        }
        let ticks = match track.timing {
            Timing::Stamps => 0,
            Timing::Frames(n) => n,
            Timing::Opus => opus_ticks(head).ok_or(Mp4Error::Malformed)?,
        };
        self.samples += 1;
        if self.samples > MAX_SAMPLES {
            return Err(Mp4Error::TooLarge);
        }
        track.samples.push(Coded {
            pts,
            ticks,
            offset,
            size,
            key,
        });
        Ok(())
    }

    /// Whether track `index` was declared.
    pub(crate) fn has(&self, index: u8) -> bool {
        self.tracks
            .get(usize::from(index))
            .is_some_and(Option::is_some)
    }

    /// The tracks with samples. Audio frames follow one another; video
    /// decode times follow presentation order when the encoder reordered
    /// nothing, else they are the sorted presentation times, with
    /// composition offsets for the difference.
    pub(crate) fn finish(self) -> Result<Vec<Track>, Mp4Error> {
        let mut out = Vec::new();
        for t in self.tracks.into_iter().flatten() {
            if t.samples.is_empty() {
                continue;
            }
            let samples = match t.timing {
                Timing::Stamps => video_timing(&t)?,
                Timing::Frames(_) | Timing::Opus => t
                    .samples
                    .iter()
                    .map(|s| Sample {
                        offset: s.offset,
                        size: s.size,
                        duration: s.ticks,
                        cto: 0,
                        sync: true,
                    })
                    .collect(),
            };
            out.push(Track {
                handler: t.handler,
                timescale: t.timescale,
                width: t.width,
                height: t.height,
                entry: t.entry,
                samples,
            });
        }
        if out.is_empty() {
            return Err(Mp4Error::Malformed);
        }
        Ok(out)
    }
}

/// Video sample timing from presentation timestamps (microseconds).
fn video_timing(t: &CodedTrack) -> Result<Vec<Sample>, Mp4Error> {
    let scale = i128::from(t.timescale);
    let origin = t.samples.iter().map(|s| s.pts).min().unwrap_or(0);
    let ticks =
        |us: i64| -> i64 { ((i128::from(us - origin) * scale + 500_000) / 1_000_000) as i64 };
    let pts: Vec<i64> = t.samples.iter().map(|s| ticks(s.pts)).collect();
    let mut dts = pts.clone();
    if pts.windows(2).any(|w| w[1] < w[0]) {
        dts.sort_unstable();
    }
    let n = t.samples.len();
    let mut out: Vec<Sample> = Vec::with_capacity(n);
    for i in 0..n {
        let duration = if i + 1 < n {
            u32::try_from(dts[i + 1] - dts[i]).map_err(|_| Mp4Error::Malformed)?
        } else {
            out.last().map_or(t.timescale / 30, |p| p.duration)
        };
        let s = &t.samples[i];
        out.push(Sample {
            offset: s.offset,
            size: s.size,
            duration: duration.max(1),
            cto: i32::try_from(pts[i] - dts[i]).map_err(|_| Mp4Error::Malformed)?,
            sync: s.key,
        });
    }
    Ok(out)
}

/// An Opus track's entry from its `OpusHead` configuration, or the
/// libopus defaults when the engine gave none.
pub(crate) fn opus_entry(head: &[u8], channels: u16, rate: u32) -> Result<Entry, Mp4Error> {
    if head.is_empty() {
        return Ok(Entry::Opus {
            channels,
            pre_skip: 312,
            input_rate: rate,
        });
    }
    if head.len() < 19 || head.len() > MAX_CONFIG || &head[..8] != b"OpusHead" || head[18] != 0 {
        return Err(Mp4Error::Malformed);
    }
    Ok(Entry::Opus {
        channels: u16::from(head[9]),
        pre_skip: u16::from_le_bytes([head[10], head[11]]),
        input_rate: u32::from_le_bytes([head[12], head[13], head[14], head[15]]),
    })
}

#[cfg(test)]
#[path = "mp4_tests.rs"]
mod tests;
