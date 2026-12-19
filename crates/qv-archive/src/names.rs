// SPDX-License-Identifier: AGPL-3.0-or-later

//! Entry names: decoding and the path rules (plan 0089, Decision 4).
use zeroize::Zeroizing;

use crate::{PART_MAX, PATH_MAX};

/// Code page 437, bytes 0x80–0xFF: the ZIP default for names not flagged
/// UTF-8.
const CP437: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";

/// Decodes a raw name: UTF-8 (invalid bytes replaced) when `utf8`, or
/// when it is ASCII; otherwise code page 437.
pub(crate) fn decode(raw: &[u8], utf8: bool) -> Zeroizing<String> {
    if utf8 || raw.is_ascii() {
        return Zeroizing::new(String::from_utf8_lossy(raw).into_owned());
    }
    let mut out = Zeroizing::new(String::with_capacity(raw.len() * 2));
    for &b in raw {
        match b {
            0..=0x7f => out.push(char::from(b)),
            _ => out.push(
                CP437
                    .chars()
                    .nth(usize::from(b - 0x80))
                    .unwrap_or('\u{fffd}'),
            ),
        }
    }
    out
}

/// Splits a decoded path into its parts: `/` and `\` separate, empty and
/// `.` parts are dropped, control characters become U+FFFD. `None` (not
/// listed) for a `..` part, a path over [`PATH_MAX`] bytes or a part over
/// [`PART_MAX`] bytes.
pub(crate) fn parts(path: &str) -> Option<Vec<Zeroizing<String>>> {
    if path.len() > PATH_MAX {
        return None;
    }
    let mut out = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return None,
            _ => {}
        }
        let mut clean = Zeroizing::new(String::with_capacity(part.len()));
        for c in part.chars() {
            clean.push(if c.is_control() { '\u{fffd}' } else { c });
        }
        if clean.len() > PART_MAX {
            return None;
        }
        out.push(clean);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn strings(p: Option<Vec<Zeroizing<String>>>) -> Option<Vec<String>> {
        p.map(|v| v.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn names_decode_as_utf8_or_code_page_437() {
        assert_eq!(decode("Grüße".as_bytes(), true).as_str(), "Grüße");
        assert_eq!(decode(b"plain.txt", false).as_str(), "plain.txt");
        assert_eq!(decode(b"Gr\x81\xe1e", false).as_str(), "Grüße");
        assert_eq!(decode(b"\xff", false).as_str(), "\u{a0}");
        assert_eq!(decode(b"bad\xff", true).as_str(), "bad\u{fffd}");
        assert_eq!(CP437.chars().count(), 128);
    }

    #[test]
    fn paths_split_and_unsafe_ones_are_refused() {
        assert_eq!(
            strings(parts("a/b/c.txt")),
            Some(vec!["a".into(), "b".into(), "c.txt".into()])
        );
        assert_eq!(
            strings(parts("a\\b\\c.txt")),
            Some(vec!["a".into(), "b".into(), "c.txt".into()])
        );
        assert_eq!(
            strings(parts("/abs//./x/")),
            Some(vec!["abs".into(), "x".into()])
        );
        assert_eq!(
            strings(parts("tab\there")),
            Some(vec!["tab\u{fffd}here".into()])
        );
        assert_eq!(strings(parts("./")), Some(vec![]));
        assert!(parts("a/../b").is_none());
        assert!(parts("..").is_none());
        assert!(parts(&"x".repeat(PART_MAX + 1)).is_none());
        assert!(parts(&"x".repeat(PART_MAX)).is_some());
        assert!(parts(&"ab/".repeat(PATH_MAX / 3 + 1)).is_none());
    }
}
