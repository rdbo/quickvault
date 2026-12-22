// SPDX-License-Identifier: AGPL-3.0-or-later

//! A note's formatted text (0016 §7.6): blocks of styled runs, their marked
//! text (a small part of Markdown) and the edits the note page makes. It is
//! pure text work, with no markup: the page draws elements from it. Offsets
//! are UTF-16 units, as in the DOM.
use zeroize::Zeroizing;

/// How a run of text looks.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Style {
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Struck through.
    pub strike: bool,
}

/// One part of a [`Style`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    /// Bold.
    Bold,
    /// Italic.
    Italic,
    /// Strikethrough.
    Strike,
}

impl Style {
    /// Whether `mark` is on.
    pub fn has(self, mark: Mark) -> bool {
        match mark {
            Mark::Bold => self.bold,
            Mark::Italic => self.italic,
            Mark::Strike => self.strike,
        }
    }
    /// The same style with `mark` on or off.
    #[must_use]
    pub fn with(mut self, mark: Mark, on: bool) -> Self {
        match mark {
            Mark::Bold => self.bold = on,
            Mark::Italic => self.italic = on,
            Mark::Strike => self.strike = on,
        }
        self
    }
}

/// What a line is.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Kind {
    /// Ordinary text.
    #[default]
    Text,
    /// The largest text.
    Heading,
    /// Larger text.
    Subheading,
    /// A bulleted item.
    Bullet,
    /// A numbered item.
    Number,
    /// A checklist item, checked or not.
    Check(bool),
}

impl Kind {
    /// The kind of the line Enter starts after this one.
    fn next(self) -> Self {
        match self {
            Self::Text | Self::Heading | Self::Subheading => Self::Text,
            Self::Check(_) => Self::Check(false),
            k => k,
        }
    }
    /// The same kind, whether checked or not.
    pub fn same(self, other: Self) -> bool {
        self == other || matches!((self, other), (Self::Check(_), Self::Check(_)))
    }
}

/// Text in one style.
#[derive(Clone, PartialEq)]
pub struct Run {
    /// The text; never empty, without line breaks.
    pub text: Zeroizing<String>,
    /// Its style.
    pub style: Style,
}

/// One line.
#[derive(Clone, PartialEq, Default)]
pub struct Block {
    /// What it is.
    pub kind: Kind,
    /// Its text; neighbours differ in style.
    pub runs: Vec<Run>,
}

/// A place in the text.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Debug)]
pub struct Pos {
    /// The line.
    pub block: usize,
    /// UTF-16 units into it.
    pub at: usize,
}

/// A note's text: at least one line.
#[derive(Clone, PartialEq)]
pub struct Doc {
    /// The lines.
    pub blocks: Vec<Block>,
}

impl Default for Doc {
    fn default() -> Self {
        Self {
            blocks: vec![Block::default()],
        }
    }
}

fn units(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// The byte index of UTF-16 offset `at`; inside a pair, the pair's start.
fn byte_at(s: &str, at: usize) -> usize {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        n += c.len_utf16();
        if n > at {
            return i;
        }
    }
    s.len()
}

/// The length of a numbered item's mark (`12. `) at the start of a line.
fn number_mark(line: &str) -> Option<usize> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    ((1..=9).contains(&digits) && line[digits..].starts_with(". ")).then_some(digits + 2)
}

fn check_mark(rest: &str) -> Option<bool> {
    if rest.starts_with("[ ] ") {
        Some(false)
    } else if rest.starts_with("[x] ") || rest.starts_with("[X] ") {
        Some(true)
    } else {
        None
    }
}

impl Block {
    /// The line's length in UTF-16 units.
    pub fn len(&self) -> usize {
        self.runs.iter().map(|r| units(&r.text)).sum()
    }
    /// Whether it has no text.
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }
    /// Adds text at the end, joined to a last run of the same style.
    pub fn push(&mut self, text: &str, style: Style) {
        if text.is_empty() {
            return;
        }
        match self.runs.last_mut() {
            Some(r) if r.style == style => r.text.push_str(text),
            _ => self.runs.push(Run {
                text: Zeroizing::new(text.to_owned()),
                style,
            }),
        }
    }
    fn extend(&mut self, runs: Vec<Run>) {
        for r in runs {
            self.push(&r.text, r.style);
        }
    }
    /// Takes the text from `at` on out of the line.
    fn cut(&mut self, at: usize) -> Vec<Run> {
        let mut left = Block::default();
        let mut right = Block::default();
        let mut start = 0;
        for r in self.runs.drain(..) {
            let i = byte_at(&r.text, at.saturating_sub(start));
            left.push(&r.text[..i], r.style);
            right.push(&r.text[i..], r.style);
            start += units(&r.text);
        }
        self.runs = left.runs;
        right.runs
    }
    fn restyle(&mut self, from: usize, to: usize, f: impl Fn(Style) -> Style) {
        let tail = self.cut(to);
        let mid = self.cut(from);
        for r in mid {
            self.push(&r.text, f(r.style));
        }
        self.extend(tail);
    }
    fn set_kind(&mut self, kind: Kind) {
        self.kind = kind;
        if matches!(kind, Kind::Heading | Kind::Subheading) {
            // Headings carry no bold: they are bold as drawn.
            self.restyle(0, usize::MAX, |s| s.with(Mark::Bold, false));
        }
    }
    fn text(&self) -> Zeroizing<String> {
        let mut out = Zeroizing::new(String::with_capacity(
            self.runs.iter().map(|r| r.text.len()).sum(),
        ));
        for r in &self.runs {
            out.push_str(&r.text);
        }
        out
    }

    fn parse(line: &str) -> Self {
        let (kind, rest) = if let Some(r) = line.strip_prefix("# ") {
            (Kind::Heading, r)
        } else if let Some(r) = line.strip_prefix("## ") {
            (Kind::Subheading, r)
        } else if let Some(r) = line.strip_prefix("- ") {
            match check_mark(r) {
                Some(done) => (Kind::Check(done), &r[4..]),
                None => (Kind::Bullet, r),
            }
        } else if let Some(n) = number_mark(line) {
            (Kind::Number, &line[n..])
        } else {
            (Kind::Text, line)
        };
        let mut block = Self::default();
        let mut style = Style::default();
        let mut text = Zeroizing::new(String::with_capacity(rest.len()));
        let mut chars = rest.chars().peekable();
        while let Some(c) = chars.next() {
            let mark = match c {
                '\\' => {
                    match chars.next_if(char::is_ascii_punctuation) {
                        Some(literal) => text.push(literal),
                        None => text.push(c),
                    }
                    continue;
                }
                '*' if chars.next_if_eq(&'*').is_some() => Mark::Bold,
                '*' => Mark::Italic,
                '~' if chars.next_if_eq(&'~').is_some() => Mark::Strike,
                _ => {
                    text.push(c);
                    continue;
                }
            };
            block.push(&text, style);
            text.clear();
            style = style.with(mark, !style.has(mark));
        }
        block.push(&text, style);
        block.set_kind(kind);
        block
    }

    fn write(&self, number: usize, out: &mut String) {
        match self.kind {
            Kind::Text => {}
            Kind::Heading => out.push_str("# "),
            Kind::Subheading => out.push_str("## "),
            Kind::Bullet => out.push_str("- "),
            Kind::Number => {
                out.push_str(&number.to_string());
                out.push_str(". ");
            }
            Kind::Check(false) => out.push_str("- [ ] "),
            Kind::Check(true) => out.push_str("- [x] "),
        }
        // A line that would read as another kind gets its mark escaped.
        let text = self.text();
        let escape = match self.kind {
            Kind::Text if ["# ", "## ", "- "].iter().any(|m| text.starts_with(m)) => Some(0),
            Kind::Text => number_mark(&text).map(|n| n - 2),
            Kind::Bullet => check_mark(&text).map(|_| 0),
            _ => None,
        };
        let mut on = Style::default();
        let mut turn = |to: Style, out: &mut String| {
            for (mark, sign) in [
                (Mark::Bold, "**"),
                (Mark::Italic, "*"),
                (Mark::Strike, "~~"),
            ] {
                if on.has(mark) != to.has(mark) {
                    out.push_str(sign);
                }
            }
            on = to;
        };
        let mut at = 0;
        for r in &self.runs {
            turn(r.style, out);
            for c in r.text.chars() {
                if escape == Some(at) || matches!(c, '\\' | '*' | '~') {
                    out.push('\\');
                }
                out.push(c);
                at += c.len_utf8();
            }
        }
        turn(Style::default(), out);
    }
}

impl Doc {
    /// Reads marked text. It never fails: what is not a mark is text.
    pub fn parse(source: &str) -> Self {
        Self {
            blocks: source.split('\n').map(Block::parse).collect(),
        }
    }

    /// Plain text, nothing in it read as a mark.
    pub fn from_plain(text: &str) -> Self {
        let blocks = text.split('\n').map(|line| {
            let mut b = Block::default();
            b.push(line, Style::default());
            b
        });
        Self {
            blocks: blocks.collect(),
        }
    }

    fn lines(&self, each: impl Fn(&Block, usize, &mut String)) -> Zeroizing<String> {
        let len: usize = self
            .blocks
            .iter()
            .flat_map(|b| &b.runs)
            .map(|r| r.text.len())
            .sum();
        // Room for the marks, so growing rarely leaves a copy behind.
        let mut out = Zeroizing::new(String::with_capacity(len * 2 + self.blocks.len() * 16));
        let mut number = 0;
        for (i, b) in self.blocks.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            number = if b.kind == Kind::Number {
                number + 1
            } else {
                0
            };
            each(b, number, &mut out);
        }
        out
    }

    /// The marked text.
    pub fn source(&self) -> Zeroizing<String> {
        self.lines(Block::write)
    }

    /// The text without marks; list items keep a bullet, number or box.
    pub fn plain(&self) -> Zeroizing<String> {
        self.lines(|b, number, out| {
            match b.kind {
                Kind::Text | Kind::Heading | Kind::Subheading => {}
                Kind::Bullet => out.push_str("• "),
                Kind::Number => {
                    out.push_str(&number.to_string());
                    out.push_str(". ");
                }
                Kind::Check(false) => out.push_str("☐ "),
                Kind::Check(true) => out.push_str("☑ "),
            }
            for r in &b.runs {
                out.push_str(&r.text);
            }
        })
    }

    /// Whether nothing is formatted.
    pub fn is_plain(&self) -> bool {
        self.blocks
            .iter()
            .all(|b| b.kind == Kind::Text && b.runs.iter().all(|r| r.style == Style::default()))
    }

    /// Whether it is one empty line of text.
    pub fn is_blank(&self) -> bool {
        self.blocks.len() == 1 && self.blocks[0] == Block::default()
    }

    /// The nearest place that exists.
    pub fn clamp(&self, p: Pos) -> Pos {
        let block = p.block.min(self.blocks.len().saturating_sub(1));
        let len = self.blocks.get(block).map_or(0, Block::len);
        Pos {
            block,
            at: if p.block > block { len } else { p.at.min(len) },
        }
    }

    fn order(&self, a: Pos, b: Pos) -> (Pos, Pos) {
        let (a, b) = (self.clamp(a), self.clamp(b));
        (a.min(b), a.max(b))
    }

    /// The style new text at `p` takes: the text's before it, or at the
    /// start of a line the first text's.
    pub fn style_at(&self, p: Pos) -> Style {
        let p = self.clamp(p);
        let mut end = 0;
        for r in &self.blocks[p.block].runs {
            end += units(&r.text);
            if p.at <= end {
                return r.style;
            }
        }
        Style::default()
    }

    /// Whether all text between `a` and `b` has `mark` (`false` for none).
    pub fn all_have(&self, a: Pos, b: Pos, mark: Mark) -> bool {
        let part = self.part(a, b);
        let mut runs = part.blocks.iter().flat_map(|b| &b.runs).peekable();
        runs.peek().is_some() && runs.all(|r| r.style.has(mark))
    }

    /// A copy of what lies between `a` and `b`.
    pub fn part(&self, a: Pos, b: Pos) -> Self {
        let (a, b) = self.order(a, b);
        let mut blocks = self.blocks[a.block..=b.block].to_vec();
        if let Some(last) = blocks.last_mut() {
            last.cut(b.at);
        }
        if let Some(first) = blocks.first_mut() {
            first.runs = first.cut(a.at);
        }
        Self { blocks }
    }

    /// Restyles the text between `a` and `b` (headings take no bold).
    pub fn restyle(&mut self, a: Pos, b: Pos, f: impl Fn(Style) -> Style) {
        let (a, b) = self.order(a, b);
        for i in a.block..=b.block {
            let from = if i == a.block { a.at } else { 0 };
            let to = if i == b.block { b.at } else { usize::MAX };
            let block = &mut self.blocks[i];
            block.restyle(from, to, &f);
            block.set_kind(block.kind);
        }
    }

    /// Makes every line between `a` and `b` of `kind`, or ordinary text when
    /// they all are already. A checked item stays checked.
    pub fn toggle_kind(&mut self, a: Pos, b: Pos, kind: Kind) {
        let (a, b) = self.order(a, b);
        let blocks = &mut self.blocks[a.block..=b.block];
        let off = blocks.iter().all(|x| x.kind.same(kind));
        for x in blocks {
            if off {
                x.set_kind(Kind::Text);
            } else if !x.kind.same(kind) {
                x.set_kind(kind);
            }
        }
    }

    /// Checks or unchecks an item.
    pub fn toggle_check(&mut self, block: usize) {
        if let Some(Kind::Check(done)) = self.blocks.get_mut(block).map(|b| &mut b.kind) {
            *done = !*done;
        }
    }

    /// Removes what lies between `a` and `b`, joining their lines.
    pub fn delete(&mut self, a: Pos, b: Pos) -> Pos {
        let (a, b) = self.order(a, b);
        let tail = self.blocks[b.block].cut(b.at);
        self.blocks[a.block].cut(a.at);
        self.blocks[a.block].extend(tail);
        self.blocks.drain(a.block + 1..=b.block);
        let kind = self.blocks[a.block].kind;
        self.blocks[a.block].set_kind(kind);
        a
    }

    /// Inserts plain text, its line breaks as Enter's.
    pub fn insert(&mut self, p: Pos, text: &str, style: Style) -> Pos {
        let mut p = self.clamp(p);
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                p = self.split(p);
            }
            let block = &mut self.blocks[p.block];
            let tail = block.cut(p.at);
            block.push(line, style);
            p.at += units(line);
            block.extend(tail);
            block.set_kind(block.kind);
        }
        p
    }

    /// Inserts formatted lines. The first joins the line at `p`, which takes
    /// its kind when it was empty; the text after `p` follows the last.
    pub fn insert_part(&mut self, p: Pos, part: &Doc) -> Pos {
        let p = self.clamp(p);
        let Some((first, rest)) = part.blocks.split_first() else {
            return p;
        };
        let block = &mut self.blocks[p.block];
        let tail = block.cut(p.at);
        if block.is_empty() && !rest.is_empty() {
            block.kind = first.kind;
        }
        block.extend(first.runs.clone());
        for (i, line) in rest.iter().enumerate() {
            self.blocks.insert(p.block + 1 + i, line.clone());
        }
        let last = p.block + rest.len();
        let end = Pos {
            block: last,
            at: self.blocks[last].len(),
        };
        self.blocks[last].extend(tail);
        for i in [p.block, last] {
            let kind = self.blocks[i].kind;
            self.blocks[i].set_kind(kind);
        }
        end
    }

    fn split(&mut self, p: Pos) -> Pos {
        let block = &mut self.blocks[p.block];
        let kind = block.kind;
        let tail = block.cut(p.at);
        let mut below = Block {
            kind: kind.next(),
            runs: tail,
        };
        if p.at == 0 {
            // Enter before a line moves it down as it is.
            block.kind = kind.next();
            below.kind = kind;
        }
        self.blocks.insert(p.block + 1, below);
        Pos {
            block: p.block + 1,
            at: 0,
        }
    }

    /// Enter: a new line; in an empty list item or heading, ordinary text.
    pub fn enter(&mut self, p: Pos) -> Pos {
        let p = self.clamp(p);
        let block = &mut self.blocks[p.block];
        if block.is_empty() && block.kind != Kind::Text {
            block.kind = Kind::Text;
            return p;
        }
        self.split(p)
    }

    /// Backspace at a line's start: ordinary text first, then joined to the
    /// line before.
    pub fn join_back(&mut self, block: usize) -> Pos {
        let p = self.clamp(Pos { block, at: 0 });
        if self.blocks[p.block].kind != Kind::Text {
            self.blocks[p.block].kind = Kind::Text;
            return p;
        }
        if p.block == 0 {
            return p;
        }
        let before = Pos {
            block: p.block - 1,
            at: self.blocks[p.block - 1].len(),
        };
        self.delete(before, p)
    }

    /// Delete at a line's end: the next line joins it.
    pub fn join_next(&mut self, block: usize) -> Pos {
        let end = self.clamp(Pos {
            block,
            at: usize::MAX,
        });
        if end.block + 1 == self.blocks.len() {
            return end;
        }
        self.delete(
            end,
            Pos {
                block: end.block + 1,
                at: 0,
            },
        )
    }

    /// A mark typed at the start of an ordinary line, the caret just after
    /// it: the line becomes that kind and the mark goes.
    pub fn typed_mark(&mut self, p: Pos) -> Option<Pos> {
        let p = self.clamp(p);
        let start = Pos {
            block: p.block,
            at: 0,
        };
        if self.blocks[p.block].kind != Kind::Text || p.at > 4 {
            return None;
        }
        let kind = match self.part(start, p).blocks[0].text().as_str() {
            "# " => Kind::Heading,
            "## " => Kind::Subheading,
            "- " | "* " => Kind::Bullet,
            "1. " => Kind::Number,
            "[] " | "[ ] " => Kind::Check(false),
            _ => return None,
        };
        self.delete(start, p);
        self.blocks[p.block].set_kind(kind);
        Some(start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(block: usize, at: usize) -> Pos {
        Pos { block, at }
    }
    fn source(d: &Doc) -> String {
        d.source().to_string()
    }

    #[test]
    fn marked_text_reads_and_writes_back() {
        let text = "# Trip\n## Bring\n- [ ] pass**port**\n- [x] ~~tickets~~\n- a *b* ***c***\n1. one\n2. two\n\nend";
        let d = Doc::parse(text);
        let kinds: Vec<Kind> = d.blocks.iter().map(|b| b.kind).collect();
        assert_eq!(
            kinds,
            [
                Kind::Heading,
                Kind::Subheading,
                Kind::Check(false),
                Kind::Check(true),
                Kind::Bullet,
                Kind::Number,
                Kind::Number,
                Kind::Text,
                Kind::Text
            ]
        );
        assert_eq!(source(&d), text);
        assert_eq!(
            d.plain().as_str(),
            "Trip\nBring\n☐ passport\n☑ tickets\n• a b c\n1. one\n2. two\n\nend"
        );
        assert!(!d.is_plain());
        // Unclosed marks end with their line, and headings carry no bold.
        assert_eq!(source(&Doc::parse("**a\nb")), "**a**\nb");
        assert_eq!(source(&Doc::parse("# **a** b")), "# a b");
    }

    #[test]
    fn plain_text_survives_exactly() {
        for text in [
            "",
            "\n",
            "- milk\n# not a heading\n1. x\n12. y\n- [ ] z",
            "5 * 3 ** 2 ~~ ~ C:\\*\\dir \\",
            "tail\n\n",
            "a\r\nb",
            "\\- x\n[ ] y\n##  z",
        ] {
            let d = Doc::from_plain(text);
            assert!(d.is_plain());
            let back = Doc::parse(&d.source());
            assert!(back == d, "{text:?}");
            assert_eq!(back.plain().as_str(), text);
        }
        assert_eq!(source(&Doc::from_plain("- a 1.")), "\\- a 1.");
        assert_eq!(source(&Doc::from_plain("10. a")), "10\\. a");
    }

    /// Any text, however marked, settles: what is read is written so that it
    /// reads the same.
    #[test]
    fn generated_text_round_trips() {
        let parts = [
            "*", "**", "~~", "~", "\\", "\n", "# ", "## ", "- ", "[ ] ", "[x] ", "1. ", "7", ".",
            " ", "a", "é", "😀",
        ];
        let mut seed = 0x9e37_79b9_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % 1_000_003).unwrap()
        };
        for _ in 0..5_000 {
            let text: String = (0..next() % 16)
                .map(|_| parts[next() % parts.len()])
                .collect();
            let d = Doc::parse(&text);
            assert!(Doc::parse(&d.source()) == d, "{text:?}");
            let p = Doc::from_plain(&text);
            assert!(Doc::parse(&p.source()) == p, "{text:?}");
            // Edits anywhere keep a text that reads back the same.
            let mut e = d.clone();
            let (a, b) = (at(next() % 4, next() % 9), at(next() % 4, next() % 9));
            match next() % 8 {
                0 => e.restyle(a, b, |s| s.with(Mark::Bold, true)),
                1 => e.toggle_kind(a, b, Kind::Number),
                2 => drop(e.delete(a, b)),
                3 => drop(e.insert(a, &text, Style::default().with(Mark::Italic, true))),
                4 => drop(e.enter(a)),
                5 => drop(e.join_back(a.block)),
                6 => drop(e.insert_part(a, &p)),
                _ => drop(e.join_next(a.block)),
            }
            assert!(!e.blocks.is_empty());
            assert!(Doc::parse(&e.source()) == e, "{text:?} {a:?} {b:?}");
        }
    }

    #[test]
    fn styles_and_kinds_apply_to_a_selection() {
        let mut d = Doc::from_plain("one 😀 two\nthree");
        // The pair is two units.
        d.restyle(at(0, 4), at(0, 6), |s| s.with(Mark::Bold, true));
        assert_eq!(source(&d), "one **😀** two\nthree");
        assert!(d.all_have(at(0, 4), at(0, 6), Mark::Bold));
        assert!(!d.all_have(at(0, 3), at(0, 6), Mark::Bold));
        assert!(!d.all_have(at(0, 4), at(0, 4), Mark::Bold));
        assert!(d.style_at(at(0, 6)).bold);
        assert!(!d.style_at(at(0, 4)).bold);
        d.toggle_kind(at(0, 0), at(1, 1), Kind::Check(false));
        d.toggle_check(1);
        assert_eq!(source(&d), "- [ ] one **😀** two\n- [x] three");
        assert_eq!(d.part(at(0, 7), at(1, 2)).plain().as_str(), "☐ two\n☑ th");
        d.toggle_kind(at(1, 0), at(0, 0), Kind::Check(false));
        assert_eq!(source(&d), "one **😀** two\nthree");
        d.toggle_kind(at(0, 0), at(0, 0), Kind::Heading);
        assert_eq!(source(&d), "# one 😀 two\nthree");
    }

    #[test]
    fn lines_split_join_and_take_typed_marks() {
        let mut d = Doc::parse("- [x] ab");
        assert_eq!(d.enter(at(0, 2)), at(1, 0));
        assert_eq!(source(&d), "- [x] ab\n- [ ] ");
        // Enter in an empty item ends the list.
        assert_eq!(d.enter(at(1, 0)), at(1, 0));
        assert_eq!(source(&d), "- [x] ab\n");
        assert_eq!(d.join_back(1), at(0, 2));
        assert_eq!(d.join_back(0), at(0, 0));
        assert_eq!(source(&d), "ab");
        assert_eq!(d.insert(at(0, 1), "x\ny", Style::default()), at(1, 1));
        assert_eq!(source(&d), "ax\nyb");
        assert_eq!(d.join_next(0), at(0, 2));
        assert_eq!(d.join_next(0), at(0, 4));
        assert_eq!(d.delete(at(0, 1), at(9, 9)), at(0, 1));
        assert_eq!(source(&d), "a");
        // Lines move with their kinds; one line's text goes in as it is.
        let list = Doc::parse("- [x] a**b**\n- [ ] c");
        let mut d = Doc::from_plain("one\n\ntwo");
        assert_eq!(d.insert_part(at(1, 0), &list), at(2, 1));
        assert_eq!(source(&d), "one\n- [x] a**b**\n- [ ] c\ntwo");
        let word = list.part(at(0, 1), at(0, 2));
        assert_eq!(d.insert_part(at(3, 1), &word), at(3, 2));
        assert_eq!(d.blocks[3].kind, Kind::Text);
        assert_eq!(source(&d), "one\n- [x] a**b**\n- [ ] c\nt**b**wo");
        let mut d = Doc::from_plain("[] milk");
        assert_eq!(d.typed_mark(at(0, 2)), None);
        assert_eq!(d.typed_mark(at(0, 3)), Some(at(0, 0)));
        assert_eq!(source(&d), "- [ ] milk");
        assert_eq!(d.typed_mark(at(0, 3)), None);
    }
}
