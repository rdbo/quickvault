// SPDX-License-Identifier: AGPL-3.0-or-later

//! Each board's last zoom and position on this device (0016 §4.8). A
//! `board-views` file beside `views` holds at most [`MAX_LINES`] lines
//! `<tag>=<sealed>` (hex), most recent first: the vault's `device-view` tag
//! and a note sealed under its key, `b<board id>:<x>:<y>:<zoom ‰>`. Without
//! VK the file names no vault or board. Bounded, parsed strictly, written
//! 0600 and renamed into place, as `last_view`; every failure opens boards
//! at the default view.
use std::path::Path;

use crate::last_view::{lower_hex, unhex};
use crate::prefs::{read_private, write_private};

const FILE: &str = "board-views";
const TEMP: &str = "board-views.tmp";
/// Boards remembered per vault.
pub const MAX_PER_VAULT: usize = 32;
/// Lines in the file, all vaults together.
pub const MAX_LINES: usize = 64;
/// The largest offset kept, in screen pixels either way.
pub const MAX_POS: i32 = 9_999_999;
/// Zoom range in thousandths (10%–800%, the whiteboard's).
pub const ZOOM_MIN: u16 = 100;
pub const ZOOM_MAX: u16 = 8_000;
const TAG_HEX: usize = 64;
const SEALED_HEX_MAX: usize = 2 * qv_core::DEVICE_VIEW_SEALED_MAX;
const MAX_FILE: usize = MAX_LINES * (TAG_HEX + 1 + SEALED_HEX_MAX + 1);

/// A board's view: board point (0, 0) shows at (`x`, `y`) screen pixels at
/// `zoom` thousandths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub x: i32,
    pub y: i32,
    pub zoom: u16,
}

impl View {
    /// The page's view (x, y in pixels, zoom in thousandths), or `None`
    /// when it is out of bounds.
    pub fn new(x: i32, y: i32, zoom: i32) -> Option<Self> {
        let pos = |v: i32| (-MAX_POS..=MAX_POS).contains(&v).then_some(v);
        let zoom = u16::try_from(zoom)
            .ok()
            .filter(|z| (ZOOM_MIN..=ZOOM_MAX).contains(z))?;
        Some(Self {
            x: pos(x)?,
            y: pos(y)?,
            zoom,
        })
    }
    /// The page's [x, y, zoom].
    pub fn page(self) -> [i32; 3] {
        [self.x, self.y, i32::from(self.zoom)]
    }
    /// The note for `board` (32 hex digits): at most 59 bytes.
    pub fn note(self, board: &str) -> String {
        format!("b{board}:{}:{}:{}", self.x, self.y, self.zoom)
    }
    /// A note's board and view; anything else (a group note) is `None`.
    pub fn parse(note: &[u8]) -> Option<(String, Self)> {
        let text = std::str::from_utf8(note).ok()?.strip_prefix('b')?;
        let mut parts = text.split(':');
        let board = parts.next()?;
        let num = |s: &str| {
            let digits = s.strip_prefix('-').unwrap_or(s);
            (!digits.is_empty() && digits.len() <= 7 && digits.bytes().all(|b| b.is_ascii_digit()))
                .then(|| s.parse::<i32>().ok())
                .flatten()
        };
        let x = num(parts.next()?)?;
        let y = num(parts.next()?)?;
        let zoom = parts.next()?;
        if parts.next().is_some()
            || board.len() != 32
            || !lower_hex(board)
            || zoom.is_empty()
            || zoom.len() > 4
            || !zoom.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let zoom = zoom
            .parse::<u16>()
            .ok()
            .filter(|z| (ZOOM_MIN..=ZOOM_MAX).contains(z))?;
        Some((board.to_owned(), Self { x, y, zoom }))
    }
}

/// The file's lines: (tag, sealed note), most recent first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lines(Vec<(String, Vec<u8>)>);

impl Lines {
    /// Parse bounded bytes; malformed lines are ignored.
    pub fn parse(bytes: &[u8]) -> Self {
        let mut out = Vec::new();
        if bytes.len() > MAX_FILE {
            return Self(out);
        }
        let Ok(text) = std::str::from_utf8(bytes) else {
            return Self(out);
        };
        for line in text.lines() {
            let Some((tag, sealed)) = line.split_once('=') else {
                continue;
            };
            if tag.len() != TAG_HEX
                || !lower_hex(tag)
                || sealed.is_empty()
                || sealed.len() > SEALED_HEX_MAX
            {
                continue;
            }
            if let Some(bytes) = unhex(sealed) {
                out.push((tag.to_owned(), bytes));
            }
            if out.len() == MAX_LINES {
                break;
            }
        }
        Self(out)
    }
    /// The file contents.
    pub fn encode(&self) -> String {
        let mut out = String::new();
        for (tag, sealed) in &self.0 {
            out.push_str(tag);
            out.push('=');
            for b in sealed {
                out.push_str(&format!("{b:02x}"));
            }
            out.push('\n');
        }
        out
    }
    /// The sealed notes filed under `tag`, most recent first.
    pub fn under<'a>(&'a self, tag: &'a str) -> impl Iterator<Item = &'a [u8]> + 'a {
        self.0
            .iter()
            .filter(move |(t, _)| t == tag)
            .map(|(_, s)| s.as_slice())
    }
    /// Replaces the notes under `tag` with `sealed` (most recent first, at
    /// most [`MAX_PER_VAULT`]) ahead of the other vaults' lines, keeping at
    /// most [`MAX_LINES`].
    pub fn replace(&mut self, tag: &str, sealed: Vec<Vec<u8>>) {
        if tag.len() != TAG_HEX || !lower_hex(tag) {
            return;
        }
        let mut out: Vec<(String, Vec<u8>)> = sealed
            .into_iter()
            .filter(|s| !s.is_empty() && s.len() * 2 <= SEALED_HEX_MAX)
            .take(MAX_PER_VAULT)
            .map(|s| (tag.to_owned(), s))
            .collect();
        out.extend(self.0.drain(..).filter(|(t, _)| t != tag));
        out.truncate(MAX_LINES);
        self.0 = out;
    }
    /// Load from the private app directory; any problem gives none.
    pub fn load(base: &Path) -> Self {
        read_private(&base.join(FILE), MAX_FILE).map_or_else(Self::default, |b| Self::parse(&b))
    }
    /// Save atomically: a fresh 0600 temporary file renamed into place.
    pub fn save(&self, base: &Path) -> std::io::Result<()> {
        write_private(base, FILE, TEMP, self.encode().as_bytes())
    }
}

/// This vault's remembered views, from its sealed notes: (board ID, view),
/// most recent first, at most [`MAX_PER_VAULT`], one per board.
pub(crate) fn restore(session: &qv_core::Session, lines: &Lines) -> Vec<(String, View)> {
    let Ok(tag) = session.device_view_tag() else {
        return Vec::new();
    };
    let mut out: Vec<(String, View)> = Vec::new();
    for sealed in lines.under(&tag) {
        let Ok(note) = session.open_device_view(sealed) else {
            continue;
        };
        if let Some((board, view)) = View::parse(note.expose_secret())
            && !out.iter().any(|(b, _)| *b == board)
        {
            out.push((board, view));
        }
        if out.len() == MAX_PER_VAULT {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn tag(n: u8) -> String {
        format!("{n:02x}").repeat(32)
    }
    const BOARD: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn views_are_bounded_and_round_trip_through_notes() {
        let v = View::new(-40, 1_235, 1_500).unwrap();
        assert_eq!(
            v,
            View {
                x: -40,
                y: 1_235,
                zoom: 1_500
            }
        );
        assert_eq!(v.page(), [-40, 1_235, 1_500]);
        let note = View::new(-MAX_POS, MAX_POS, 100).unwrap().note(BOARD);
        assert!(
            note.len() <= qv_core::DEVICE_VIEW_NOTE_MAX,
            "{}",
            note.len()
        );
        assert_eq!(
            View::parse(v.note(BOARD).as_bytes()),
            Some((BOARD.to_owned(), v))
        );
        assert_eq!(
            View::parse(note.as_bytes()).map(|(_, v)| v.page()),
            Some([-MAX_POS, MAX_POS, 100])
        );
        // Out of range: refused.
        for (x, y, z) in [
            (MAX_POS + 1, 0, 1_000),
            (0, -MAX_POS - 1, 1_000),
            (0, 0, 99),
            (0, 0, 8_001),
            (0, 0, -1_000),
            (0, 0, 70_000),
        ] {
            assert_eq!(View::new(x, y, z), None, "{x} {y} {z}");
        }
    }

    #[test]
    fn notes_are_parsed_strictly() {
        for bad in [
            "",
            BOARD,
            "0123456789abcdef0123456789abcdef",
            "bABCDEF6789abcdef0123456789abcdef:1:2:1000",
            "b0123:1:2:1000",
            &format!("b{BOARD}:1:2"),
            &format!("b{BOARD}:1:2:1000:4"),
            &format!("b{BOARD}:+1:2:1000"),
            &format!("b{BOARD}:1:2:99"),
            &format!("b{BOARD}:1:2:8001"),
            &format!("b{BOARD}:10000000:2:1000"),
            &format!("b{BOARD}::2:1000"),
            &format!("b{BOARD}:-:2:1000"),
            &format!("b{BOARD}:1:2: 100"),
        ] {
            assert_eq!(View::parse(bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn lines_keep_each_vault_bounded_and_the_rest_after() {
        let mut l = Lines::default();
        l.replace(&tag(1), vec![vec![1]; 40]);
        assert_eq!(l.under(&tag(1)).count(), MAX_PER_VAULT);
        l.replace(&tag(2), vec![vec![2]; 40]);
        assert_eq!(l.under(&tag(2)).count(), MAX_PER_VAULT);
        assert_eq!(l.under(&tag(1)).count(), MAX_PER_VAULT);
        l.replace(&tag(3), vec![vec![3]]);
        assert_eq!(l.0.len(), MAX_LINES);
        assert_eq!(l.0[0].0, tag(3));
        assert_eq!(
            l.under(&tag(1)).count(),
            MAX_PER_VAULT - 1,
            "oldest dropped"
        );
        // A bad tag changes nothing; an oversized note is dropped.
        let before = l.clone();
        l.replace("nope", vec![vec![9]]);
        assert_eq!(l, before);
        l.replace(&tag(3), vec![vec![0; qv_core::DEVICE_VIEW_SEALED_MAX + 1]]);
        assert_eq!(l.under(&tag(3)).count(), 0);
        // Round trip, and malformed lines are skipped.
        let mut text = Lines::parse(l.encode().as_bytes()).encode();
        assert_eq!(text, l.encode());
        text.insert_str(0, "short=00\nnot a line\n");
        assert_eq!(Lines::parse(text.as_bytes()).encode(), l.encode());
        assert_eq!(Lines::parse(&vec![b'a'; MAX_FILE + 1]), Lines::default());
    }
}
