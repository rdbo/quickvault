// SPDX-License-Identifier: AGPL-3.0-or-later

//! The app's non-secret preferences file (0009 §1.8, plan 0040 R2): the theme,
//! the protection status the user last acknowledged, whether quick unlock
//! was turned off (plan 0045), whether Files thumbnails are off (0016
//! §6.5) and whether screenshots are allowed (0008 §3). Bounded, parsed
//! strictly, never read through a link, written to a 0600 temporary file and
//! renamed into place. Every failure falls back to the defaults.
use qv_core::platform::{Evidence, ProtectionStatus};
use std::io::{Read, Write};
use std::path::Path;

/// Largest preferences file read or written.
pub const MAX_PREFS: usize = 256;
const FILE: &str = "preferences";
const TEMP: &str = "preferences.tmp";
/// Longest acknowledged-status fingerprint accepted.
const MAX_FINGERPRINT: usize = 32;

/// The app colour theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Theme {
    /// Dark (the default).
    #[default]
    Dark,
    /// Light.
    Light,
    /// Follow the operating system.
    System,
}
impl Theme {
    /// The stored and CSS name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::System => "system",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        match s {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

/// Parsed preferences. Holds no vault data, name or path.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Prefs {
    /// The colour theme.
    pub theme: Theme,
    /// The reduced-protection status the user acknowledged, if any.
    pub protection: Option<String>,
    /// Files thumbnails are turned off on this device (0016 §6.5).
    pub thumbnails_off: bool,
    /// Screenshots of the app are allowed on this device (Android, 0008 §3).
    pub screenshots: bool,
}
impl Prefs {
    /// Parse bounded bytes; unknown keys and malformed lines are ignored.
    pub fn parse(bytes: &[u8]) -> Self {
        let mut prefs = Self::default();
        if bytes.len() > MAX_PREFS {
            return prefs;
        }
        let Ok(text) = std::str::from_utf8(bytes) else {
            return prefs;
        };
        for line in text.lines() {
            match line.split_once('=') {
                Some(("theme", v)) => {
                    if let Some(t) = Theme::parse(v) {
                        prefs.theme = t;
                    }
                }
                Some(("protection", v)) if valid_fingerprint(v) => {
                    prefs.protection = Some(v.to_owned());
                }
                Some(("thumbnails", "off")) => prefs.thumbnails_off = true,
                Some(("screenshots", "on")) => prefs.screenshots = true,
                _ => {}
            }
        }
        prefs
    }
    /// The file contents.
    pub fn encode(&self) -> String {
        let mut out = format!("theme={}\n", self.theme.name());
        if let Some(p) = self.protection.as_deref().filter(|p| valid_fingerprint(p)) {
            out.push_str("protection=");
            out.push_str(p);
            out.push('\n');
        }
        if self.thumbnails_off {
            out.push_str("thumbnails=off\n");
        }
        if self.screenshots {
            out.push_str("screenshots=on\n");
        }
        out
    }
    /// Load from the private app directory; any problem gives the defaults.
    pub fn load(base: &Path) -> Self {
        read_private(&base.join(FILE), MAX_PREFS).map_or_else(Self::default, |b| Self::parse(&b))
    }
    /// Save atomically: a fresh 0600 temporary file renamed into place.
    pub fn save(&self, base: &Path) -> std::io::Result<()> {
        let text = self.encode();
        if text.len() > MAX_PREFS {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        write_private(base, FILE, TEMP, text.as_bytes())
    }
}
/// Read a small private file: a regular file (never through a link) of at
/// most `max` bytes, else `None`.
pub(crate) fn read_private(path: &Path, max: usize) -> Option<Vec<u8>> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() && m.len() <= max as u64 => {}
        _ => return None,
    }
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::with_capacity(max.min(4096));
    file.take(max as u64 + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() <= max).then_some(bytes)
}
/// Write a small private file atomically: a fresh 0600 temporary file in
/// `base`, synced and renamed into place. A non-file temporary path refuses.
pub(crate) fn write_private(
    base: &Path,
    file: &str,
    temp: &str,
    bytes: &[u8],
) -> std::io::Result<()> {
    let temp = base.join(temp);
    match std::fs::symlink_metadata(&temp) {
        Ok(m) if m.file_type().is_file() => std::fs::remove_file(&temp)?,
        Ok(_) => return Err(std::io::ErrorKind::AlreadyExists.into()),
        Err(_) => {}
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut out = options.open(&temp)?;
    out.write_all(bytes)?;
    out.sync_all()?;
    drop(out);
    std::fs::rename(&temp, base.join(file))
}
fn valid_fingerprint(v: &str) -> bool {
    !v.is_empty() && v.len() <= MAX_FINGERPRINT && v.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// A short code for a reduced protection status, or `None` when protection
/// is complete and no acknowledgement is needed (0008 §1.3, 0009 §1.8).
pub fn fingerprint(status: &ProtectionStatus, process_reduced: bool) -> Option<String> {
    if !status.is_reduced() && !process_reduced {
        return None;
    }
    let e = |v: Evidence| match v {
        Evidence::Verified => 'v',
        Evidence::KnownGap => 'g',
        Evidence::Unknown => 'u',
    };
    let b = |v: bool| if v { '1' } else { '0' };
    Some(format!(
        "s{}w{}h{}l{}c{}p{}",
        e(status.storage),
        e(status.swap),
        e(status.hibernation),
        b(status.lifecycle),
        b(status.clipboard),
        b(process_reduced)
    ))
}
/// How well this device protects a vault at rest and in use (0009 §1.8,
/// plan 0045). Presentation only: the acknowledgement still follows
/// [`ProtectionStatus::is_reduced`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// A known storage gap (unencrypted disk).
    VeryLow,
    /// Storage not confirmed, or a known swap or hibernation gap.
    Low,
    /// Storage verified; swap or hibernation not confirmed.
    Medium,
    /// Storage, swap and hibernation verified; something else missing.
    High,
    /// Everything QuickVault checks is in place.
    Maximum,
}
impl Level {
    /// The visible name.
    pub fn label(self) -> &'static str {
        match self {
            Self::VeryLow => "Very low",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Maximum => "Maximum",
        }
    }
    /// The CSS tone of its chip.
    pub fn tone(self) -> &'static str {
        match self {
            Self::VeryLow | Self::Low => "bad",
            Self::Medium => "warn",
            Self::High | Self::Maximum => "ok",
        }
    }
}
/// The level of a protection status (see [`Level`]).
pub fn level(status: &ProtectionStatus, process_reduced: bool) -> Level {
    use Evidence::{KnownGap, Verified};
    let disk = [status.storage, status.swap, status.hibernation];
    if status.storage == KnownGap {
        Level::VeryLow
    } else if status.storage != Verified || disk.contains(&KnownGap) {
        Level::Low
    } else if disk.iter().any(|e| *e != Verified) {
        Level::Medium
    } else if !status.lifecycle || !status.clipboard || process_reduced {
        Level::High
    } else {
        Level::Maximum
    }
}
/// Whether the acknowledged fingerprint covers the current one. Where
/// lifecycle monitoring is mandatory (every platform but Linux) the app does
/// not run without it, so its bit is not compared: a status read before the
/// first native report must not ask again (plan 0044 note 9).
pub fn acknowledged(current: Option<&str>, saved: Option<&str>, lifecycle_required: bool) -> bool {
    let norm = |v: &str| {
        if lifecycle_required {
            v.replace("l0", "l1")
        } else {
            v.to_owned()
        }
    };
    match (current, saved) {
        (None, _) => true,
        (Some(c), Some(s)) => norm(c) == norm(s),
        (Some(_), None) => false,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn status(storage: Evidence, lifecycle: bool) -> ProtectionStatus {
        ProtectionStatus {
            storage,
            swap: Evidence::Verified,
            hibernation: Evidence::Verified,
            lifecycle,
            clipboard: true,
            quick_unlock: false,
        }
    }
    #[test]
    fn prefs_parse_is_strict_bounded_and_round_trips() {
        assert_eq!(Prefs::parse(b""), Prefs::default());
        assert_eq!(Prefs::default().theme, Theme::Dark);
        let p = Prefs::parse(b"theme=light\nprotection=svwvhvl0c1p0\nother=x\n");
        assert_eq!(p.theme, Theme::Light);
        assert_eq!(p.protection.as_deref(), Some("svwvhvl0c1p0"));
        assert_eq!(Prefs::parse(p.encode().as_bytes()), p);
        assert!(!p.thumbnails_off);
        let off = Prefs::parse(b"thumbnails=off\n");
        assert!(off.thumbnails_off);
        assert_eq!(Prefs::parse(off.encode().as_bytes()), off);
        assert!(!Prefs::parse(b"thumbnails=no\n").thumbnails_off);
        // Screenshots are allowed only by the exact line.
        assert!(!p.screenshots);
        let shots = Prefs::parse(b"screenshots=on\n");
        assert!(shots.screenshots);
        assert_eq!(Prefs::parse(shots.encode().as_bytes()), shots);
        for other in [
            &b"screenshots=yes\n"[..],
            b"screenshots=On\n",
            b"screenshots= on\n",
        ] {
            assert!(!Prefs::parse(other).screenshots);
        }
        // Malformed values are ignored, not partially applied.
        let bad = Prefs::parse(b"theme=neon\nprotection=a b\nprotection=../x\n");
        assert_eq!(bad, Prefs::default());
        assert_eq!(Prefs::parse(&[b'a'; MAX_PREFS + 1]), Prefs::default());
        assert_eq!(Prefs::parse(b"theme=\xff"), Prefs::default());
        let long = format!("protection={}", "a".repeat(MAX_FINGERPRINT + 1));
        assert_eq!(Prefs::parse(long.as_bytes()).protection, None);
        // The device-wide `quick=off` of before plan 0074 is dropped: each
        // vault's own setting is in the vault list.
        assert_eq!(Prefs::parse(b"quick=off\n"), Prefs::default());
        // Every key at its longest still fits the bound.
        let full = Prefs {
            theme: Theme::System,
            protection: Some("a".repeat(MAX_FINGERPRINT)),
            thumbnails_off: true,
            screenshots: true,
        };
        assert!(full.encode().len() <= MAX_PREFS);
        assert_eq!(Prefs::parse(full.encode().as_bytes()), full);
    }
    #[test]
    fn protection_levels_follow_the_table() {
        use Evidence::{KnownGap, Unknown, Verified};
        let all = |storage, swap, hibernation| ProtectionStatus {
            storage,
            swap,
            hibernation,
            lifecycle: true,
            clipboard: true,
            quick_unlock: false,
        };
        let full = all(Verified, Verified, Verified);
        assert_eq!(level(&full, false), Level::Maximum);
        assert_eq!(level(&full, true), Level::High);
        for missing in [
            ProtectionStatus {
                lifecycle: false,
                ..full
            },
            ProtectionStatus {
                clipboard: false,
                ..full
            },
        ] {
            assert_eq!(level(&missing, false), Level::High);
        }
        assert_eq!(
            level(&all(Verified, Unknown, Verified), false),
            Level::Medium
        );
        assert_eq!(
            level(&all(Verified, Verified, Unknown), true),
            Level::Medium
        );
        assert_eq!(level(&all(Verified, KnownGap, Verified), false), Level::Low);
        assert_eq!(level(&all(Verified, Verified, KnownGap), false), Level::Low);
        assert_eq!(level(&all(Unknown, Verified, Verified), false), Level::Low);
        assert_eq!(level(&all(Unknown, Unknown, Unknown), false), Level::Low);
        assert_eq!(
            level(&all(KnownGap, Verified, Verified), false),
            Level::VeryLow
        );
        assert_eq!(
            level(&all(KnownGap, KnownGap, KnownGap), true),
            Level::VeryLow
        );
        // Below High is exactly where the acknowledgement is asked for
        // (lock detection aside, which caps at High).
        for s in [Verified, Unknown, KnownGap] {
            for w in [Verified, Unknown, KnownGap] {
                let st = all(s, w, Verified);
                assert_eq!(level(&st, false) < Level::High, st.is_reduced());
            }
        }
        assert!(Level::Low < Level::Medium && Level::High < Level::Maximum);
        assert_eq!(Level::VeryLow.label(), "Very low");
    }
    #[test]
    fn prefs_files_are_private_atomic_and_never_followed() {
        let dir = std::env::temp_dir().join(format!("qv-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(Prefs::load(&dir), Prefs::default());
        let p = Prefs {
            theme: Theme::System,
            protection: Some("suwuhul1c1p0".into()),
            thumbnails_off: true,
            screenshots: true,
        };
        p.save(&dir).unwrap();
        assert_eq!(Prefs::load(&dir), p);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
            // A link in place of the file is not followed.
            std::fs::remove_file(dir.join(FILE)).unwrap();
            std::fs::write(dir.join("target"), b"theme=light\n").unwrap();
            std::os::unix::fs::symlink(dir.join("target"), dir.join(FILE)).unwrap();
            assert_eq!(Prefs::load(&dir), Prefs::default());
            // A link in place of the temporary file is refused, not written through.
            std::fs::remove_file(dir.join(FILE)).unwrap();
            std::os::unix::fs::symlink(dir.join("target"), dir.join(TEMP)).unwrap();
            assert!(p.save(&dir).is_err());
            assert_eq!(std::fs::read(dir.join("target")).unwrap(), b"theme=light\n");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn protection_fingerprint_only_for_reduced_status() {
        let full = status(Evidence::Verified, true);
        assert_eq!(fingerprint(&full, false), None);
        assert!(fingerprint(&full, true).is_some());
        let a = fingerprint(&status(Evidence::Unknown, true), false).unwrap();
        let b = fingerprint(&status(Evidence::Unknown, false), false).unwrap();
        assert_ne!(a, b);
        assert!(valid_fingerprint(&a));
    }
    #[test]
    fn acknowledgement_ignores_lifecycle_only_where_it_is_required() {
        let on = fingerprint(&status(Evidence::Unknown, true), false).unwrap();
        let off = fingerprint(&status(Evidence::Unknown, false), false).unwrap();
        let other = fingerprint(&status(Evidence::KnownGap, true), false).unwrap();
        assert!(acknowledged(None, None, false));
        assert!(!acknowledged(Some(&on), None, true));
        assert!(acknowledged(Some(&on), Some(&on), false));
        // Linux: a lost lifecycle is a changed status.
        assert!(!acknowledged(Some(&off), Some(&on), false));
        // Android: a transient reading before the first report is not.
        assert!(acknowledged(Some(&off), Some(&on), true));
        assert!(acknowledged(Some(&on), Some(&off), true));
        assert!(!acknowledged(Some(&other), Some(&on), true));
        // The owner's saved value on the phone.
        assert!(acknowledged(
            Some("suwuhul0c1p0"),
            Some("suwuhul1c1p0"),
            true
        ));
    }
}
