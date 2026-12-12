// SPDX-License-Identifier: AGPL-3.0-or-later

//! Board scenes (0016 §4.2–4.4): the line-based scene text of a board's
//! `Drawing` field, parsed with every bound checked before it sizes an
//! allocation, serialized canonically, and edited by bounded operations
//! with undo. Unknown element kinds are kept verbatim in place; anything
//! malformed makes the board read-only, never rewritten.
use std::collections::VecDeque;
use std::fmt::Write as _;
use zeroize::Zeroizing;

/// The longest scene, in bytes: the field limit (0004 §4.1).
pub const MAX_SCENE: usize = 256 * 1024;
/// The most elements a scene holds.
pub const MAX_ELEMENTS: usize = 10_000;
/// The most points of a freehand stroke.
pub const MAX_POINTS: usize = 4096;
/// The longest text element, in UTF-8 bytes (unescaped).
pub const MAX_TEXT: usize = 2000;
/// The largest coordinate magnitude.
pub const MAX_COORD: i32 = 1_000_000;
/// Undo keeps at most this many changes…
pub const UNDO_DEPTH: usize = 100;
/// …holding at most this many bytes of elements.
pub const UNDO_BYTES: usize = 8 * 1024 * 1024;
const HEADER: &str = "qvboard 1";

/// What an element is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A freehand stroke.
    Pen,
    /// A rectangle.
    Rect,
    /// An ellipse in its box.
    Ellipse,
    /// A diamond in its box.
    Diamond,
    /// A line.
    Line,
    /// An arrow, its head at the second point.
    Arrow,
    /// Text.
    Text,
    /// A Vault item chip.
    Item,
}

impl Kind {
    fn letter(self) -> char {
        match self {
            Self::Pen => 'p',
            Self::Rect => 'r',
            Self::Ellipse => 'e',
            Self::Diamond => 'd',
            Self::Line => 'l',
            Self::Arrow => 'a',
            Self::Text => 't',
            Self::Item => 'i',
        }
    }
    fn from_letter(c: u8) -> Option<Self> {
        Some(match c {
            b'p' => Self::Pen,
            b'r' => Self::Rect,
            b'e' => Self::Ellipse,
            b'd' => Self::Diamond,
            b'l' => Self::Line,
            b'a' => Self::Arrow,
            b't' => Self::Text,
            b'i' => Self::Item,
            _ => return None,
        })
    }
    /// Kinds with a box `[x, y, w, h]`.
    pub fn boxed(self) -> bool {
        matches!(self, Self::Rect | Self::Ellipse | Self::Diamond)
    }
    /// Kinds with two points `[x1, y1, x2, y2]`.
    pub fn segment(self) -> bool {
        matches!(self, Self::Line | Self::Arrow)
    }
}

/// One element. `geom` is `[x, y, w, h]` for a box, `[x1, y1, x2, y2]` for
/// a line or arrow, `[x, y, 0, 0]` for text and chips; a stroke uses
/// `points` (absolute). Fields a kind does not use are zero or empty.
#[derive(Clone, PartialEq)]
pub struct Element {
    /// Unique in the scene, 1 or more.
    pub id: u32,
    /// The kind.
    pub kind: Kind,
    /// Colour 0–7.
    pub stroke: u8,
    /// 0 none, 1–8 a tint of colour `fill − 1`.
    pub fill: u8,
    /// 1–3.
    pub width: u8,
    /// See the type's documentation.
    pub geom: [i32; 4],
    /// A stroke's points.
    pub points: Vec<(i32, i32)>,
    /// A text's size, 1–3.
    pub size: u8,
    /// A text's text.
    pub text: Zeroizing<String>,
    /// A chip's record ID.
    pub link: Option<[u8; 16]>,
}

impl std::fmt::Debug for Element {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Element({:?} {})", self.kind, self.id)
    }
}

/// One scene line: an element, or a later app's element kept as it is.
#[derive(Clone, PartialEq)]
pub enum Line {
    /// A known element.
    Known(Element),
    /// An element of an unknown kind, verbatim (without its LF).
    Unknown {
        /// Its id (unique like any other).
        id: u32,
        /// The whole line.
        raw: Zeroizing<String>,
    },
}

impl Line {
    /// Its id.
    pub fn id(&self) -> u32 {
        match self {
            Self::Known(e) => e.id,
            Self::Unknown { id, .. } => *id,
        }
    }
    /// Its serialized length, LF included.
    fn bytes(&self) -> usize {
        match self {
            Self::Known(e) => line_of(e).len() + 1,
            Self::Unknown { raw, .. } => raw.len() + 1,
        }
    }
}

impl std::fmt::Debug for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Known(e) => e.fmt(f),
            Self::Unknown { id, .. } => write!(f, "Unknown({id})"),
        }
    }
}

/// A scene: lines in drawing order and their serialized size.
#[derive(Clone, PartialEq, Debug)]
pub struct Scene {
    lines: Vec<Line>,
    bytes: usize,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            bytes: HEADER.len() + 1,
        }
    }
}

impl Scene {
    /// The lines, back to front.
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }
    /// The serialized size in bytes.
    pub fn bytes(&self) -> usize {
        self.bytes
    }
    fn position(&self, id: u32) -> Option<usize> {
        self.lines.iter().position(|l| l.id() == id)
    }
}

/// The result of reading a scene (0016 §4.3).
#[derive(Debug, PartialEq)]
pub enum Parsed {
    /// Editable.
    Ok(Scene),
    /// Shown as far as it parsed, never written; `newer` when a later
    /// format version wrote it.
    ReadOnly {
        /// What parsed before the problem.
        partial: Scene,
        /// A later version.
        newer: bool,
    },
}

/// Why an operation was refused; the scene is unchanged.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SceneError {
    /// It would exceed the scene's size or element limit.
    TooLarge,
    /// An element breaks 0016 §4.2.
    Invalid,
    /// An id it names is not in the scene, or names a kept unknown line.
    Missing,
    /// The id is already used.
    Duplicate,
    /// Nothing to undo or redo.
    Nothing,
}

fn coord(v: i32) -> bool {
    (-MAX_COORD..=MAX_COORD).contains(&v)
}

/// Whether an element follows 0016 §4.2 on its own.
pub fn valid(e: &Element) -> bool {
    let style = e.id >= 1 && e.stroke <= 7 && e.fill <= 8 && (1..=3).contains(&e.width);
    let geom = e.geom.iter().all(|v| coord(*v));
    let shape = match e.kind {
        Kind::Pen => {
            (2..=MAX_POINTS).contains(&e.points.len())
                && e.points.iter().all(|(x, y)| coord(*x) && coord(*y))
                && e.geom == [0; 4]
        }
        k if k.boxed() => e.geom[2] >= 0 && e.geom[3] >= 0 && e.points.is_empty(),
        k if k.segment() => e.points.is_empty(),
        Kind::Text => {
            (1..=3).contains(&e.size)
                && !e.text.is_empty()
                && e.text.len() <= MAX_TEXT
                && e.geom[2] == 0
                && e.geom[3] == 0
                && e.points.is_empty()
        }
        Kind::Item => e.link.is_some() && e.geom[2] == 0 && e.geom[3] == 0 && e.points.is_empty(),
        _ => false,
    };
    let unused = (e.kind == Kind::Text || e.text.is_empty())
        && (e.kind == Kind::Item || e.link.is_none())
        && (e.kind == Kind::Text || e.size == 0);
    style && geom && shape && unused
}

fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '%' => out.push_str("%25"),
            '\n' => out.push_str("%0A"),
            '\r' => out.push_str("%0D"),
            c => out.push(c),
        }
    }
}

fn hex(out: &mut String, id: &[u8; 16]) {
    for b in id {
        let _ = write!(out, "{b:02x}");
    }
}

/// One element's line, without its LF.
fn line_of(e: &Element) -> Zeroizing<String> {
    let mut s = Zeroizing::new(String::with_capacity(
        32 + e.points.len() * 8 + e.text.len(),
    ));
    let _ = write!(
        s,
        "{} {} {} {} {}",
        e.kind.letter(),
        e.id,
        e.stroke,
        e.fill,
        e.width
    );
    match e.kind {
        Kind::Pen => {
            let mut prev: Option<(i32, i32)> = None;
            for &(x, y) in &e.points {
                let (dx, dy) = match prev {
                    // Bounded coordinates: differences fit in i32.
                    Some((px, py)) => (x - px, y - py),
                    None => (x, y),
                };
                let _ = write!(s, " {dx} {dy}");
                prev = Some((x, y));
            }
        }
        Kind::Text => {
            let _ = write!(s, " {} {} {} ", e.geom[0], e.geom[1], e.size);
            escape(&mut s, &e.text);
        }
        Kind::Item => {
            let _ = write!(s, " {} {} ", e.geom[0], e.geom[1]);
            if let Some(id) = &e.link {
                hex(&mut s, id);
            }
        }
        _ => {
            for v in e.geom {
                let _ = write!(s, " {v}");
            }
        }
    }
    s
}

/// The scene's text, as stored.
pub fn serialize(scene: &Scene) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(scene.bytes));
    out.push_str(HEADER);
    out.push('\n');
    for l in &scene.lines {
        match l {
            Line::Known(e) => out.push_str(&line_of(e)),
            Line::Unknown { raw, .. } => out.push_str(raw),
        }
        out.push('\n');
    }
    out
}

fn int(token: &str) -> Option<i64> {
    let digits = token.strip_prefix('-').unwrap_or(token);
    if digits.is_empty() || digits.len() > 10 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    token.parse::<i64>().ok()
}

fn small(token: &str, max: u8) -> Option<u8> {
    int(token)
        .filter(|v| (0..=i64::from(max)).contains(v))
        .and_then(|v| u8::try_from(v).ok())
}

fn coordinate(token: &str) -> Option<i32> {
    int(token)
        .filter(|v| (-i64::from(MAX_COORD)..=i64::from(MAX_COORD)).contains(v))
        .and_then(|v| i32::try_from(v).ok())
}

fn unescape(text: &str) -> Option<Zeroizing<String>> {
    let mut out = Zeroizing::new(String::with_capacity(text.len()));
    let mut rest = text;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let code = rest.get(i..i + 3)?;
        out.push(match code {
            "%25" => '%',
            "%0A" => '\n',
            "%0D" => '\r',
            _ => return None,
        });
        rest = &rest[i + 3..];
    }
    out.push_str(rest);
    Some(out)
}

fn record_id(text: &str) -> Option<[u8; 16]> {
    crate::tasks::parse_id(text).map(|r| r.0)
}

fn parse_id(token: &str) -> Option<u32> {
    int(token)
        .filter(|v| *v >= 1)
        .and_then(|v| u32::try_from(v).ok())
}

/// One line (no LF). `None` when malformed.
fn parse_line(line: &str) -> Option<Line> {
    let mut tokens = line.splitn(6, ' ');
    let kind = tokens.next()?;
    let id = parse_id(tokens.next()?)?;
    let kind_byte = match kind.as_bytes() {
        [b] if b.is_ascii_lowercase() => *b,
        _ => return None,
    };
    let Some(kind) = Kind::from_letter(kind_byte) else {
        return Some(Line::Unknown {
            id,
            raw: Zeroizing::new(line.to_owned()),
        });
    };
    let stroke = small(tokens.next()?, 7)?;
    let fill = small(tokens.next()?, 8)?;
    let width = small(tokens.next()?, 3).filter(|w| *w >= 1)?;
    let rest = tokens.next()?;
    let mut e = Element {
        id,
        kind,
        stroke,
        fill,
        width,
        geom: [0; 4],
        points: Vec::new(),
        size: 0,
        text: Zeroizing::new(String::new()),
        link: None,
    };
    match kind {
        Kind::Pen => {
            let mut values = rest.split(' ');
            let (mut x, mut y) = (
                coordinate(values.next()?)? as i64,
                coordinate(values.next()?)? as i64,
            );
            e.points
                .push((i32::try_from(x).ok()?, i32::try_from(y).ok()?));
            while let Some(dx) = values.next() {
                let dy = values.next()?;
                if e.points.len() == MAX_POINTS {
                    return None;
                }
                x += int(dx)?;
                y += int(dy)?;
                let (px, py) = (i32::try_from(x).ok()?, i32::try_from(y).ok()?);
                if !coord(px) || !coord(py) {
                    return None;
                }
                e.points.push((px, py));
            }
        }
        Kind::Text => {
            let mut parts = rest.splitn(4, ' ');
            e.geom[0] = coordinate(parts.next()?)?;
            e.geom[1] = coordinate(parts.next()?)?;
            e.size = small(parts.next()?, 3)?;
            let raw = parts.next()?;
            if raw.len() > 3 * MAX_TEXT {
                return None;
            }
            e.text = unescape(raw)?;
        }
        Kind::Item => {
            let mut parts = rest.split(' ');
            e.geom[0] = coordinate(parts.next()?)?;
            e.geom[1] = coordinate(parts.next()?)?;
            e.link = Some(record_id(parts.next()?)?);
            if parts.next().is_some() {
                return None;
            }
        }
        _ => {
            let mut parts = rest.split(' ');
            for g in &mut e.geom {
                *g = coordinate(parts.next()?)?;
            }
            if parts.next().is_some() {
                return None;
            }
        }
    }
    valid(&e).then_some(Line::Known(e))
}

/// Reads a scene (0016 §4.3). An empty text is an empty scene.
pub fn parse(text: &str) -> Parsed {
    let malformed = |partial: Scene| Parsed::ReadOnly {
        partial,
        newer: false,
    };
    if text.is_empty() {
        return Parsed::Ok(Scene::default());
    }
    if text.len() > MAX_SCENE {
        return malformed(Scene::default());
    }
    let body = text.strip_suffix('\n').unwrap_or(text);
    let mut lines = body.split('\n');
    let first = lines.next().unwrap_or_default();
    if first != HEADER {
        let newer = first
            .strip_prefix("qvboard ")
            .and_then(|v| {
                v.parse::<u32>()
                    .ok()
                    .filter(|_| v.bytes().all(|b| b.is_ascii_digit()))
            })
            .is_some_and(|v| v > 1);
        return Parsed::ReadOnly {
            partial: Scene::default(),
            newer,
        };
    }
    let mut scene = Scene::default();
    let mut seen = std::collections::BTreeSet::new();
    for line in lines {
        if scene.lines.len() == MAX_ELEMENTS || line.is_empty() || line.contains('\r') {
            return malformed(scene);
        }
        let Some(parsed) = parse_line(line) else {
            return malformed(scene);
        };
        if !seen.insert(parsed.id()) {
            return malformed(scene);
        }
        scene.bytes += parsed.bytes();
        scene.lines.push(parsed);
    }
    if scene.bytes > MAX_SCENE {
        return malformed(Scene::default());
    }
    Parsed::Ok(scene)
}

/// One undoable change: `before` lines leave (at their old indices), then
/// `after` lines enter (at their new indices), both ascending.
#[derive(Clone)]
struct Change {
    before: Vec<(usize, Line)>,
    after: Vec<(usize, Line)>,
}

impl Change {
    fn bytes(&self) -> usize {
        self.before
            .iter()
            .chain(&self.after)
            .map(|(_, l)| l.bytes())
            .sum()
    }
}

/// Applies `out` then `into` to `lines` (both ascending).
fn shift(lines: &mut Vec<Line>, out: &[(usize, Line)], into: &[(usize, Line)]) {
    for (i, _) in out.iter().rev() {
        if *i < lines.len() {
            lines.remove(*i);
        }
    }
    for (i, l) in into {
        let at = (*i).min(lines.len());
        lines.insert(at, l.clone());
    }
}

/// An operation from the page (0016 §4.4).
#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    /// Add an element on top.
    Add(Element),
    /// Replace an element of the same id and kind (text edits, resizes).
    Replace(Element),
    /// Move elements by an offset.
    Move(Vec<u32>, i32, i32),
    /// Restyle elements: stroke, fill, width (each optional).
    Style(Vec<u32>, Option<u8>, Option<u8>, Option<u8>),
    /// Remove elements.
    Remove(Vec<u32>),
    /// Remove every known element (later apps' lines stay).
    Clear,
    /// Undo the last change.
    Undo,
    /// Redo the last undone change.
    Redo,
}

/// The open board's scene with its undo history (memory only).
#[derive(Default)]
pub struct Editor {
    scene: Scene,
    undo: VecDeque<Change>,
    redo: Vec<Change>,
    undo_bytes: usize,
}

fn moved(e: &Element, dx: i32, dy: i32) -> Option<Element> {
    let mut m = e.clone();
    let add = |v: i32, d: i32| v.checked_add(d).filter(|v| coord(*v));
    match e.kind {
        Kind::Pen => {
            for p in &mut m.points {
                *p = (add(p.0, dx)?, add(p.1, dy)?);
            }
        }
        k if k.segment() => {
            m.geom = [
                add(e.geom[0], dx)?,
                add(e.geom[1], dy)?,
                add(e.geom[2], dx)?,
                add(e.geom[3], dy)?,
            ];
        }
        _ => {
            m.geom[0] = add(e.geom[0], dx)?;
            m.geom[1] = add(e.geom[1], dy)?;
        }
    }
    Some(m)
}

impl Editor {
    /// An editor over a scene.
    pub fn new(scene: Scene) -> Self {
        Self {
            scene,
            ..Self::default()
        }
    }
    /// The scene.
    pub fn scene(&self) -> &Scene {
        &self.scene
    }
    /// Whether undo and redo have something.
    pub fn history(&self) -> (bool, bool) {
        (!self.undo.is_empty(), !self.redo.is_empty())
    }

    /// The known elements an op names, with their indices; refuses unknown
    /// ids and kept unknown lines.
    fn named(&self, ids: &[u32]) -> Result<Vec<(usize, Element)>, SceneError> {
        if ids.is_empty() || ids.len() > MAX_ELEMENTS {
            return Err(SceneError::Invalid);
        }
        let wanted: std::collections::BTreeSet<u32> = ids.iter().copied().collect();
        let found: Vec<(usize, Element)> = self
            .scene
            .lines
            .iter()
            .enumerate()
            .filter(|(_, l)| wanted.contains(&l.id()))
            .map(|(i, l)| match l {
                Line::Known(e) => Ok((i, e.clone())),
                Line::Unknown { .. } => Err(SceneError::Missing),
            })
            .collect::<Result<_, _>>()?;
        if found.len() != wanted.len() {
            return Err(SceneError::Missing);
        }
        Ok(found)
    }

    /// Applies one operation; on error nothing changes.
    pub fn apply(&mut self, op: Op) -> Result<(), SceneError> {
        let change = match op {
            Op::Undo => {
                let c = self.undo.pop_back().ok_or(SceneError::Nothing)?;
                self.undo_bytes = self.undo_bytes.saturating_sub(c.bytes());
                self.commit(&c.after, &c.before);
                self.redo.push(c);
                return Ok(());
            }
            Op::Redo => {
                let c = self.redo.pop().ok_or(SceneError::Nothing)?;
                self.commit(&c.before, &c.after);
                self.remember(c);
                return Ok(());
            }
            Op::Add(e) => {
                if !valid(&e) {
                    return Err(SceneError::Invalid);
                }
                if self.scene.position(e.id).is_some() {
                    return Err(SceneError::Duplicate);
                }
                if self.scene.lines.len() >= MAX_ELEMENTS {
                    return Err(SceneError::TooLarge);
                }
                Change {
                    before: Vec::new(),
                    after: vec![(self.scene.lines.len(), Line::Known(e))],
                }
            }
            Op::Replace(e) => {
                if !valid(&e) {
                    return Err(SceneError::Invalid);
                }
                let (i, old) = self.named(&[e.id])?.pop().ok_or(SceneError::Missing)?;
                if old.kind != e.kind {
                    return Err(SceneError::Invalid);
                }
                Change {
                    before: vec![(i, Line::Known(old))],
                    after: vec![(i, Line::Known(e))],
                }
            }
            Op::Move(ids, dx, dy) => {
                let found = self.named(&ids)?;
                let after = found
                    .iter()
                    .map(|(i, e)| moved(e, dx, dy).map(|m| (*i, Line::Known(m))))
                    .collect::<Option<Vec<_>>>()
                    .ok_or(SceneError::Invalid)?;
                Change {
                    before: found
                        .into_iter()
                        .map(|(i, e)| (i, Line::Known(e)))
                        .collect(),
                    after,
                }
            }
            Op::Style(ids, stroke, fill, width) => {
                let found = self.named(&ids)?;
                let mut after = Vec::with_capacity(found.len());
                for (i, e) in &found {
                    let mut s = e.clone();
                    s.stroke = stroke.unwrap_or(s.stroke);
                    s.fill = fill.unwrap_or(s.fill);
                    s.width = width.unwrap_or(s.width);
                    if !valid(&s) {
                        return Err(SceneError::Invalid);
                    }
                    after.push((*i, Line::Known(s)));
                }
                Change {
                    before: found
                        .into_iter()
                        .map(|(i, e)| (i, Line::Known(e)))
                        .collect(),
                    after,
                }
            }
            Op::Remove(ids) => Change {
                before: self
                    .named(&ids)?
                    .into_iter()
                    .map(|(i, e)| (i, Line::Known(e)))
                    .collect(),
                after: Vec::new(),
            },
            Op::Clear => {
                let before: Vec<(usize, Line)> = self
                    .scene
                    .lines
                    .iter()
                    .enumerate()
                    .filter(|(_, l)| matches!(l, Line::Known(_)))
                    .map(|(i, l)| (i, l.clone()))
                    .collect();
                if before.is_empty() {
                    return Err(SceneError::Nothing);
                }
                Change {
                    before,
                    after: Vec::new(),
                }
            }
        };
        let grown = self.scene.bytes + change.after.iter().map(|(_, l)| l.bytes()).sum::<usize>();
        let shrunk = change.before.iter().map(|(_, l)| l.bytes()).sum::<usize>();
        if grown.saturating_sub(shrunk) > MAX_SCENE {
            return Err(SceneError::TooLarge);
        }
        self.commit(&change.before, &change.after);
        self.redo.clear();
        self.remember(change);
        Ok(())
    }

    fn commit(&mut self, out: &[(usize, Line)], into: &[(usize, Line)]) {
        shift(&mut self.scene.lines, out, into);
        self.scene.bytes =
            HEADER.len() + 1 + self.scene.lines.iter().map(Line::bytes).sum::<usize>();
    }

    fn remember(&mut self, change: Change) {
        self.undo_bytes += change.bytes();
        self.undo.push_back(change);
        while self.undo.len() > UNDO_DEPTH || self.undo_bytes > UNDO_BYTES {
            match self.undo.pop_front() {
                Some(old) => self.undo_bytes = self.undo_bytes.saturating_sub(old.bytes()),
                None => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(id: u32, kind: Kind) -> Element {
        Element {
            id,
            kind,
            stroke: 1,
            fill: 0,
            width: 2,
            geom: match kind {
                Kind::Pen => [0; 4],
                Kind::Text | Kind::Item => [10, 20, 0, 0],
                _ => [10, 20, 30, 40],
            },
            points: if kind == Kind::Pen {
                vec![(1, 2), (3, 5), (-4, 0)]
            } else {
                Vec::new()
            },
            size: if kind == Kind::Text { 2 } else { 0 },
            text: Zeroizing::new(if kind == Kind::Text {
                "50% off\nnext line".to_owned()
            } else {
                String::new()
            }),
            link: (kind == Kind::Item).then_some([0xab; 16]),
        }
    }

    fn scene(text: &str) -> Scene {
        match parse(text) {
            Parsed::Ok(s) => s,
            other => panic!("not editable: {other:?}"),
        }
    }

    const GOLDEN: &str = "qvboard 1\n\
p 1 0 0 2 10 -20 5 5 -3 0\n\
r 2 3 4 1 0 0 100 50\n\
e 3 1 0 3 -5 -5 10 10\n\
d 4 7 8 1 1 2 3 4\n\
l 5 0 0 1 0 0 -1000000 1000000\n\
a 6 2 0 2 1 1 2 2\n\
t 7 0 0 1 4 4 3 Hello world, 100%25%0Ain two lines\n\
i 8 0 0 1 40 50 00112233445566778899aabbccddeeff\n\
z 9 anything a later app writes 1 2 3\n";

    #[test]
    fn the_golden_scene_round_trips_exactly() {
        let s = scene(GOLDEN);
        assert_eq!(serialize(&s).as_str(), GOLDEN);
        assert_eq!(s.bytes(), GOLDEN.len());
        let ids: Vec<u32> = s.lines().iter().map(Line::id).collect();
        assert_eq!(ids, (1..=9).collect::<Vec<_>>());
        let Line::Known(pen) = &s.lines()[0] else {
            panic!()
        };
        assert_eq!(pen.points, [(10, -20), (15, -15), (12, -15)]);
        let Line::Known(text) = &s.lines()[6] else {
            panic!()
        };
        assert_eq!(text.text.as_str(), "Hello world, 100%\nin two lines");
        assert_eq!(text.size, 3);
        let Line::Known(chip) = &s.lines()[7] else {
            panic!()
        };
        assert_eq!(chip.link.unwrap()[15], 0xff);
        assert!(matches!(&s.lines()[8], Line::Unknown { id: 9, .. }));
        // Without the final LF it reads the same; an empty text is empty.
        assert_eq!(scene(GOLDEN.trim_end_matches('\n')), s);
        assert_eq!(scene(""), Scene::default());
        assert_eq!(serialize(&Scene::default()).as_str(), "qvboard 1\n");
    }

    #[test]
    fn malformed_scenes_are_read_only_with_what_parsed() {
        let head = "qvboard 1\nr 1 0 0 1 0 0 1 1\n";
        for bad in [
            "r 1 0 0 1 0 0 1 1",                              // duplicate id
            "r 0 0 0 1 0 0 1 1",                              // id 0
            "r 4294967296 0 0 1 0 0 1 1",                     // id too large
            "r 2 8 0 1 0 0 1 1",                              // stroke
            "r 2 0 9 1 0 0 1 1",                              // fill
            "r 2 0 0 0 0 0 1 1",                              // width 0
            "r 2 0 0 4 0 0 1 1",                              // width 4
            "r 2 0 0 1 0 0 -1 1",                             // negative size
            "r 2 0 0 1 0 0 1",                                // too few
            "r 2 0 0 1 0 0 1 1 1",                            // too many
            "r 2 0 0 1 1000001 0 1 1",                        // coordinate
            "r 2 0 0 1 +1 0 1 1",                             // sign
            "r 2 0 0 1 0x1 0 1 1",                            // not decimal
            "r  2 0 0 1 0 0 1 1",                             // double space
            "R 2 0 0 1 0 0 1 1",                              // upper case kind
            "rr 2 0 0 1 0 0 1 1",                             // long kind
            "",                                               // empty line
            "r 2 0 0 1 0 0 1 1\r",                            // CR
            "p 2 0 0 1 5 5",                                  // one point
            "p 2 0 0 1 5 5 1",                                // odd deltas
            "p 2 0 0 1 999999 0 2 0",                         // delta leaves the range
            "t 2 0 0 1 0 0 1 ",                               // empty text
            "t 2 0 0 1 0 0 4 x",                              // size
            "t 2 0 0 1 0 0 1 %41",                            // unknown escape
            "t 2 0 0 1 0 0 1 %0",                             // cut escape
            "i 2 0 0 1 0 0 00112233",                         // short id
            "i 2 0 0 1 0 0 00112233445566778899AABBCCDDEEFF", // upper case
            "z 0 later app",                                  // unknown kind, bad id
            "z",                                              // unknown kind, no id
        ] {
            let text = format!("{head}{bad}\n");
            match parse(&text) {
                Parsed::ReadOnly { partial, newer } => {
                    assert!(!newer, "{bad:?}");
                    assert!(!partial.lines().is_empty(), "{bad:?}: keeps what parsed");
                }
                Parsed::Ok(_) => panic!("accepted {bad:?}"),
            }
        }
        for header in ["qvboard 2", "qvboard 10"] {
            assert!(matches!(
                parse(&format!("{header}\nanything\n")),
                Parsed::ReadOnly { newer: true, .. }
            ));
        }
        for header in [
            "qvboard 0",
            "qvboard",
            "QVBOARD 1",
            "qvboard 1 ",
            "qvboard +2",
            "hello",
        ] {
            assert!(
                matches!(
                    parse(&format!("{header}\n")),
                    Parsed::ReadOnly { newer: false, .. }
                ),
                "{header:?}"
            );
        }
    }

    #[test]
    fn limits_are_checked_before_they_size_anything() {
        // Too long as a whole.
        let long = format!("qvboard 1\n{}", "x".repeat(MAX_SCENE));
        assert!(matches!(parse(&long), Parsed::ReadOnly { .. }));
        // Too many points in one stroke.
        let mut pen = String::from("qvboard 1\np 1 0 0 1 0 0");
        for _ in 0..MAX_POINTS {
            pen.push_str(" 1 1");
        }
        assert!(matches!(parse(&pen), Parsed::ReadOnly { .. }));
        // Exactly the most points is fine.
        let mut pen = String::from("qvboard 1\np 1 0 0 1 0 0");
        for _ in 0..MAX_POINTS - 1 {
            pen.push_str(" 0 1");
        }
        assert!(matches!(parse(&pen), Parsed::Ok(_)));
        // Too many elements.
        let mut many = String::from("qvboard 1\n");
        for i in 1..=MAX_ELEMENTS + 1 {
            many.push_str(&format!("l {i} 0 0 1 0 0 1 1\n"));
        }
        if many.len() <= MAX_SCENE {
            assert!(matches!(parse(&many), Parsed::ReadOnly { .. }));
        }
        // Text over its limit, after unescaping or before.
        let text = format!("qvboard 1\nt 1 0 0 1 0 0 1 {}\n", "a".repeat(MAX_TEXT + 1));
        assert!(matches!(parse(&text), Parsed::ReadOnly { .. }));
        let text = format!("qvboard 1\nt 1 0 0 1 0 0 1 {}\n", "%25".repeat(MAX_TEXT));
        assert!(matches!(parse(&text), Parsed::Ok(_)));
        let text = format!(
            "qvboard 1\nt 1 0 0 1 0 0 1 {}\n",
            "%25".repeat(MAX_TEXT + 1)
        );
        assert!(matches!(parse(&text), Parsed::ReadOnly { .. }));
    }

    #[test]
    fn operations_check_limits_and_change_nothing_when_refused() {
        let mut ed = Editor::new(scene(GOLDEN));
        let start = ed.scene().clone();
        for (op, why) in [
            (Op::Add(el(1, Kind::Rect)), SceneError::Duplicate),
            (
                Op::Add(Element {
                    width: 0,
                    ..el(20, Kind::Rect)
                }),
                SceneError::Invalid,
            ),
            (
                Op::Add(Element {
                    id: 0,
                    ..el(20, Kind::Rect)
                }),
                SceneError::Invalid,
            ),
            (
                Op::Add(Element {
                    points: vec![(0, 0)],
                    ..el(20, Kind::Pen)
                }),
                SceneError::Invalid,
            ),
            (
                Op::Add(Element {
                    link: None,
                    ..el(20, Kind::Item)
                }),
                SceneError::Invalid,
            ),
            (
                Op::Add(Element {
                    text: Zeroizing::new("x".into()),
                    ..el(20, Kind::Rect)
                }),
                SceneError::Invalid,
            ),
            (
                Op::Add(Element {
                    text: Zeroizing::new("a".repeat(MAX_TEXT + 1)),
                    ..el(20, Kind::Text)
                }),
                SceneError::Invalid,
            ),
            (Op::Replace(el(2, Kind::Ellipse)), SceneError::Invalid),
            (Op::Replace(el(99, Kind::Rect)), SceneError::Missing),
            (Op::Move(vec![2, 99], 1, 1), SceneError::Missing),
            (Op::Move(vec![9], 1, 1), SceneError::Missing),
            (Op::Move(vec![5], -1, 0), SceneError::Invalid),
            (Op::Move(vec![], 1, 0), SceneError::Invalid),
            (Op::Style(vec![2], Some(8), None, None), SceneError::Invalid),
            (Op::Style(vec![2], None, None, Some(0)), SceneError::Invalid),
            (Op::Remove(vec![9]), SceneError::Missing),
            (Op::Undo, SceneError::Nothing),
            (Op::Redo, SceneError::Nothing),
        ] {
            assert_eq!(ed.apply(op.clone()), Err(why), "{op:?}");
            assert_eq!(ed.scene(), &start, "{op:?} changed the scene");
        }
        // A scene near its byte limit refuses growth.
        let mut big = Editor::default();
        let mut id = 1;
        loop {
            let mut e = el(id, Kind::Text);
            e.text = Zeroizing::new("w".repeat(MAX_TEXT));
            match big.apply(Op::Add(e)) {
                Ok(()) => id += 1,
                Err(e) => {
                    assert_eq!(e, SceneError::TooLarge);
                    break;
                }
            }
        }
        assert!(big.scene().bytes() <= MAX_SCENE);
        assert_eq!(big.scene().bytes(), serialize(big.scene()).len());
        let full = big.scene().clone();
        let mut more = el(1_000_000, Kind::Text);
        more.text = Zeroizing::new("w".repeat(MAX_TEXT));
        assert_eq!(big.apply(Op::Add(more)), Err(SceneError::TooLarge));
        assert_eq!(big.scene(), &full);
    }

    #[test]
    fn edits_undo_and_redo_restore_exact_scenes() {
        let mut ed = Editor::new(scene(GOLDEN));
        let mut states = vec![serialize(ed.scene())];
        let ops = [
            Op::Add(el(20, Kind::Text)),
            Op::Add(el(21, Kind::Pen)),
            Op::Move(vec![2, 21, 5, 7], 7, -3),
            Op::Style(vec![1, 3], Some(5), Some(2), None),
            Op::Replace(Element {
                text: Zeroizing::new("edited".into()),
                ..el(20, Kind::Text)
            }),
            Op::Remove(vec![4, 20]),
            Op::Clear,
        ];
        for op in ops {
            ed.apply(op.clone()).unwrap();
            let now = serialize(ed.scene());
            assert_eq!(ed.scene().bytes(), now.len(), "{op:?}");
            assert_eq!(
                scene(&now),
                *ed.scene(),
                "{op:?} serializes to what parses back"
            );
            states.push(now);
        }
        // Clear keeps the later app's line.
        assert_eq!(
            states.last().unwrap().as_str(),
            "qvboard 1\nz 9 anything a later app writes 1 2 3\n"
        );
        for want in states.iter().rev().skip(1) {
            ed.apply(Op::Undo).unwrap();
            assert_eq!(&serialize(ed.scene()), want);
        }
        assert_eq!(ed.apply(Op::Undo), Err(SceneError::Nothing));
        for want in states.iter().skip(1) {
            ed.apply(Op::Redo).unwrap();
            assert_eq!(&serialize(ed.scene()), want);
        }
        // A new change after undo drops the redo history.
        ed.apply(Op::Undo).unwrap();
        ed.apply(Op::Add(el(30, Kind::Line))).unwrap();
        assert_eq!(ed.apply(Op::Redo), Err(SceneError::Nothing));
        // Moved positions are exact and stay in order.
        let moved = scene(&states[3]);
        let Line::Known(r) = &moved.lines()[1] else {
            panic!()
        };
        assert_eq!(r.geom, [7, -3, 100, 50]);
    }

    #[test]
    fn undo_keeps_a_bounded_history() {
        let mut ed = Editor::default();
        for id in 1..=(UNDO_DEPTH as u32 + 20) {
            ed.apply(Op::Add(el(id, Kind::Rect))).unwrap();
        }
        let mut undone = 0;
        while ed.apply(Op::Undo).is_ok() {
            undone += 1;
        }
        assert_eq!(undone, UNDO_DEPTH);
        assert_eq!(ed.scene().lines().len(), 20);
    }
}
