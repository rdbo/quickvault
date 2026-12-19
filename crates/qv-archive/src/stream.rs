// SPDX-License-Identifier: AGPL-3.0-or-later

//! Compressed streams: gzip (several members), xz (several streams), bzip2
//! (several streams) and zstd (several frames, skippable frames skipped).
//! A stream holding a TAR is a compressed TAR; anything else is a single
//! compressed file.
use std::io::{self, BufRead, BufReader, Cursor, Read};

use flate2::read::MultiGzDecoder;
use ruzstd::decoding::{FrameDecoder, StreamingDecoder};
use zeroize::Zeroizing;

use crate::names::parts;
use crate::tar::{self, Feed};
use crate::{
    ArchiveError, Container, Format, Index, Limits, Location, State, Tree, WINDOW_MAX, read_up_to,
};

/// Skippable zstd frames passed over at most between two frames.
const SKIPS_MAX: usize = 64;

/// The decompressed stream of a compressed TAR or single file.
pub(crate) fn decoder<'a>(
    r: impl Read + 'a,
    format: Format,
) -> Result<Box<dyn Read + 'a>, ArchiveError> {
    Ok(match format {
        Format::TarGz | Format::Gz => Box::new(MultiGzDecoder::new(BufReader::new(r))),
        Format::TarXz | Format::Xz => {
            let kib = u32::try_from(WINDOW_MAX / 1024).unwrap_or(u32::MAX);
            Box::new(lzma_rust2::XzReader::new_mem_limit(
                BufReader::new(r),
                true,
                kib,
            ))
        }
        Format::TarBz2 | Format::Bz2 => Box::new(bzip2::read::MultiBzDecoder::new(r)),
        Format::TarZst | Format::Zst => Box::new(Zstd::new(BufReader::new(r))),
        Format::Zip | Format::Tar => return Err(ArchiveError::Damaged),
    })
}

/// Lists a compressed stream: a TAR inside, or one file.
pub(crate) fn list(
    r: impl Read,
    container: Container,
    limits: Limits,
) -> Result<Index, ArchiveError> {
    let (tar_format, single) = match container {
        Container::Gzip => (Format::TarGz, Format::Gz),
        Container::Xz => (Format::TarXz, Format::Xz),
        Container::Bzip2 => (Format::TarBz2, Format::Bz2),
        Container::Zstd => (Format::TarZst, Format::Zst),
        Container::Zip | Container::Tar => return Err(ArchiveError::Damaged),
    };
    // gzip may name the file it holds.
    let mut name: Option<Zeroizing<String>> = None;
    let mut head = Zeroizing::new([0u8; 512]);
    let (n, rest): (usize, Box<dyn Read + '_>) = if container == Container::Gzip {
        let mut gz = MultiGzDecoder::new(BufReader::new(r));
        let n = read_up_to(&mut gz, &mut *head)?;
        if let Some(raw) = gz.header().and_then(|h| h.filename()) {
            // ISO 8859-1, as the gzip format says.
            name = Some(Zeroizing::new(raw.iter().map(|b| char::from(*b)).collect()));
        }
        (n, Box::new(gz))
    } else {
        let mut d = decoder(r, single)?;
        let n = read_up_to(&mut d, &mut *head)?;
        (n, d)
    };
    if n == 512 && tar::is_header(&*head) {
        let chained = Box::new(Cursor::new(Zeroizing::new(head.to_vec())).chain(rest));
        let mut feed = Feed::new(chained, limits.stream);
        return tar::list(&mut feed, tar_format, limits);
    }
    // A single file: the stream must decompress cleanly here once more
    // when it is read; its size is not known up front.
    let mut tree = Tree::new(limits);
    let name = name
        .and_then(|n| parts(&n))
        .and_then(|mut p| p.pop())
        .unwrap_or_default();
    tree.files.push(crate::File {
        name,
        folder: 0,
        size: None,
        state: State::Ok,
        at: Location::Single,
    });
    Ok(tree.finish(single))
}

/// The content of a single compressed file, at most `STREAM_MAX` bytes.
pub(crate) fn single<'a>(
    r: impl Read + 'a,
    format: Format,
) -> Result<Box<dyn Read + 'a>, ArchiveError> {
    Ok(Box::new(Feed::new(decoder(r, format)?, crate::STREAM_MAX)))
}

/// zstd frames one after another; skippable frames are passed over.
struct Zstd<R: Read> {
    frame: Option<StreamingDecoder<BufReader<R>, FrameDecoder>>,
    source: Option<BufReader<R>>,
}
impl<R: Read> Zstd<R> {
    fn new(source: BufReader<R>) -> Self {
        Self {
            frame: None,
            source: Some(source),
        }
    }
    /// Starts the next frame; `false` at the end of the input.
    fn next_frame(&mut self, mut decoder: FrameDecoder) -> io::Result<bool> {
        let Some(mut source) = self.source.take() else {
            return Ok(false);
        };
        let invalid = || io::Error::from(io::ErrorKind::InvalidData);
        for _ in 0..=SKIPS_MAX {
            let head = source.fill_buf()?;
            if head.is_empty() {
                return Ok(false);
            }
            if head.len() >= 4 && (head[0] & 0xf0, &head[1..4]) == (0x50, &[0x2a, 0x4d, 0x18][..]) {
                let mut frame = [0u8; 8];
                source.read_exact(&mut frame)?;
                let len = u64::from(u32::from_le_bytes([frame[4], frame[5], frame[6], frame[7]]));
                let skipped = io::copy(&mut (&mut source).take(len), &mut io::sink())?;
                if skipped != len {
                    return Err(invalid());
                }
                continue;
            }
            decoder.set_max_window_size(WINDOW_MAX);
            let frame =
                StreamingDecoder::new_with_decoder(source, decoder).map_err(|_| invalid())?;
            self.frame = Some(frame);
            return Ok(true);
        }
        Err(invalid())
    }
}
impl<R: Read> Read for Zstd<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if let Some(frame) = self.frame.as_mut() {
                let n = frame.read(buf)?;
                if n > 0 {
                    return Ok(n);
                }
                // This frame is done: its checksum, when it has one, must
                // match (ruzstd leaves the comparison to the caller); then
                // the next frame, if any.
                let Some(frame) = self.frame.take() else {
                    return Ok(0);
                };
                let (source, decoder) = frame.into_parts();
                if !decoder.is_finished() {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                if let Some(stored) = decoder.get_checksum_from_data()
                    && decoder.get_calculated_checksum() != Some(stored)
                {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                self.source = Some(source);
                if !self.next_frame(decoder)? {
                    return Ok(0);
                }
            } else if !self.next_frame(FrameDecoder::new())? {
                return Ok(0);
            }
        }
    }
}
