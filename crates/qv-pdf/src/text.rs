// SPDX-License-Identifier: AGPL-3.0-or-later

//! Find in a PDF (0003 §6.4, plan 0087): a page's text with the box of
//! each character, and case-insensitive matching over it. The text stays
//! in protected containers; callers pass only match boxes on.
use hayro::hayro_interpret::font::{GlyphRun, OutlineGlyph};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{BezPath, Point, Rect};
use zeroize::Zeroizing;

/// Characters kept per page.
pub const TEXT_MAX: usize = 100_000;
/// Query characters at most.
pub const QUERY_MAX: usize = 256;
/// A glyph's assumed vertical extent in its 1,000-unit em: descender to
/// ascender.
const EM_LOW: f64 = -200.0;
const EM_HIGH: f64 = 800.0;
/// Advance assumed when a font gives none.
const ADVANCE_DEFAULT: f64 = 500.0;
/// No box: a separator the extractor inferred.
const NO_BOX: [f32; 4] = [0.0; 4];

/// Folds a character for matching: lower case, white space as one space.
fn fold(c: char, out: &mut impl FnMut(char)) {
    if c.is_whitespace() {
        out(' ');
    } else {
        c.to_lowercase().for_each(out);
    }
}

/// A folded search query.
pub struct Query(Zeroizing<Vec<char>>);

impl Query {
    /// The query for `text`: `None` when it is empty after trimming or
    /// longer than [`QUERY_MAX`] characters.
    pub fn new(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > QUERY_MAX {
            return None;
        }
        let mut chars = Zeroizing::new(Vec::with_capacity(text.len()));
        for c in text.chars() {
            fold(c, &mut |f| {
                if !(f == ' ' && chars.last() == Some(&' ')) {
                    chars.push(f);
                }
            });
        }
        Some(Self(chars))
    }
}

/// A page's text: folded characters, each with its box in page points
/// (the rotated page, origin at the top left). Inferred separators have no
/// box. No `Debug`.
#[derive(Default)]
pub struct PageText {
    chars: Zeroizing<Vec<char>>,
    boxes: Zeroizing<Vec<[f32; 4]>>,
}

impl PageText {
    /// Memory held, in bytes.
    pub fn bytes(&self) -> usize {
        self.chars.capacity() * 4 + self.boxes.capacity() * 16
    }

    /// Whether the page has no text.
    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    fn push(&mut self, c: char, at: [f32; 4]) {
        if self.chars.len() >= TEXT_MAX {
            return;
        }
        if c == ' ' && matches!(self.chars.last(), None | Some(' ')) {
            return;
        }
        self.chars.push(c);
        self.boxes.push(at);
    }

    /// Up to `limit` non-overlapping matches of `query`, in reading order,
    /// each as its characters' boxes merged into one box per line.
    pub fn find(&self, query: &Query, limit: usize) -> Vec<Vec<[f32; 4]>> {
        let (text, query) = (&self.chars[..], &query.0[..]);
        let mut found = Vec::new();
        let mut at = 0;
        while found.len() < limit && at + query.len() <= text.len() {
            if text[at..at + query.len()] == *query {
                found.push(merge(&self.boxes[at..at + query.len()]));
                at += query.len();
            } else {
                at += 1;
            }
        }
        found
    }
}

/// Character boxes merged into one box per run on the same line, for
/// text running across the page or, on a turned page, down it.
fn merge(boxes: &[[f32; 4]]) -> Vec<[f32; 4]> {
    // Overlap of two spans; negative is the gap between them.
    let overlap = |a0: f32, a1: f32, b0: f32, b1: f32| a1.min(b1) - a0.max(b0);
    let mut runs: Vec<[f32; 4]> = Vec::new();
    for b in boxes.iter().filter(|b| **b != NO_BOX) {
        let joins = runs.last().is_some_and(|r| {
            let (h, w) = (
                (r[3] - r[1]).min(b[3] - b[1]),
                (r[2] - r[0]).min(b[2] - b[0]),
            );
            let (x, y) = (
                overlap(r[0], r[2], b[0], b[2]),
                overlap(r[1], r[3], b[1], b[3]),
            );
            // Side by side on one line, or one under the other in a column
            // of turned text, with at most half an em between.
            (y * 2.0 >= h && x >= -h * 0.5) || (x * 2.0 >= w && y >= -w * 0.5)
        });
        match runs.last_mut() {
            Some(r) if joins => {
                *r = [
                    r[0].min(b[0]),
                    r[1].min(b[1]),
                    r[2].max(b[2]),
                    r[3].max(b[3]),
                ];
            }
            _ => runs.push(*b),
        }
    }
    runs
}

/// Where the last glyph ended, to infer spaces and line breaks.
struct Pen {
    end: Point,
    em: f64,
}

/// A device that records text and ignores everything else.
#[derive(Default)]
struct Collect {
    text: PageText,
    pen: Option<Pen>,
}

impl Collect {
    fn glyph(&mut self, unicode: Option<BfString>, advance: f64, to_page: hayro::kurbo::Affine) {
        let origin = to_page * Point::new(0.0, 0.0);
        let end = to_page * Point::new(advance, 0.0);
        let em = (to_page * Point::new(0.0, 1000.0) - origin).hypot();
        if !em.is_finite() || em <= 0.0 {
            return;
        }
        if let Some(pen) = &self.pen {
            // Measured along the writing direction (rotated pages too): a
            // gap is a space, a jump across it or back is a new line.
            let step = origin - pen.end;
            let em = pen.em.max(em);
            let dir = end - origin;
            let len = dir.hypot();
            let (along, across) = if len > 0.0 {
                (
                    (step.x * dir.x + step.y * dir.y) / len,
                    (step.x * dir.y - step.y * dir.x) / len,
                )
            } else {
                (step.x, step.y)
            };
            if across.abs() > em * 0.5 || along > em * 0.25 || along < -em {
                self.text.push(' ', NO_BOX);
            }
        }
        self.pen = Some(Pen { end, em });
        let Some(unicode) = unicode else {
            return;
        };
        let corners = [
            to_page * Point::new(0.0, EM_LOW),
            to_page * Point::new(advance, EM_LOW),
            to_page * Point::new(0.0, EM_HIGH),
            to_page * Point::new(advance, EM_HIGH),
        ];
        let mut bounds = Rect::from_points(corners[0], corners[1]);
        bounds = bounds.union_pt(corners[2]).union_pt(corners[3]);
        if ![bounds.x0, bounds.y0, bounds.x1, bounds.y1]
            .iter()
            .all(|v| v.is_finite())
        {
            return;
        }
        let chars: Vec<char> = match &unicode {
            BfString::Char(c) => vec![*c],
            BfString::String(s) => s.chars().collect(),
        };
        // A ligature's characters share its box, split along the line.
        let n = chars.len().max(1) as f64;
        for (i, c) in chars.into_iter().enumerate() {
            let x0 = bounds.x0 + bounds.width() * i as f64 / n;
            let x1 = bounds.x0 + bounds.width() * (i + 1) as f64 / n;
            let at = [x0 as f32, bounds.y0 as f32, x1 as f32, bounds.y1 as f32];
            let text = &mut self.text;
            fold(c, &mut |f| text.push(f, if f == ' ' { NO_BOX } else { at }));
        }
    }
}

fn advance(glyph: &hayro::hayro_interpret::font::Glyph<'_>) -> f64 {
    use hayro::hayro_interpret::font::Glyph;
    let width = match glyph {
        Glyph::Outline(g) => OutlineGlyph::advance_width(g),
        Glyph::Type3(g) => g.advance_width(),
    };
    width
        .map(f64::from)
        .filter(|w| w.is_finite() && *w > 0.0)
        .unwrap_or(ADVANCE_DEFAULT)
}

impl<'a> Device<'a> for Collect {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            self.glyph(
                glyph.as_unicode(),
                advance(glyph),
                props.transform * glyph.transform(),
            );
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// The text of `page`, in page points of the rotated page (origin top
/// left). The caller contains panics.
pub(crate) fn extract(page: &Page<'_>) -> PageText {
    use hayro::hayro_interpret::util::TransformExt;
    let (w, h) = page.render_dimensions();
    let cache = InterpreterCache::new();
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        Rect::new(0.0, 0.0, f64::from(w), f64::from(h)),
        &cache,
        page.xref(),
        InterpreterSettings::default(),
    );
    let mut device = Collect::default();
    interpret_page(page, &mut context, &mut device);
    let mut text = device.text;
    if text.chars.last() == Some(&' ') {
        text.chars.pop();
        text.boxes.pop();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(text: &str) -> PageText {
        let mut page = PageText::default();
        for (i, c) in text.chars().enumerate() {
            let x = i as f32 * 10.0;
            fold(c, &mut |f| {
                page.push(
                    f,
                    if f == ' ' {
                        NO_BOX
                    } else {
                        [x, 0.0, x + 10.0, 12.0]
                    },
                )
            });
        }
        page
    }

    #[test]
    fn queries_fold_case_and_space() {
        assert!(Query::new("   ").is_none());
        assert!(Query::new(&"a".repeat(QUERY_MAX + 1)).is_none());
        assert!(Query::new(&"a".repeat(QUERY_MAX)).is_some());
        let page = page("Hello   World, hello world");
        let q = Query::new(" HELLO\tworld ").unwrap();
        let found = page.find(&q, 10);
        assert_eq!(found.len(), 2);
        // Boxes per run of characters; a gap wider than half the text's
        // height splits the run (here every space is a full letter wide).
        assert_eq!(
            found[0],
            vec![[0.0, 0.0, 50.0, 12.0], [80.0, 0.0, 130.0, 12.0]]
        );
        assert_eq!(
            found[1],
            vec![[150.0, 0.0, 200.0, 12.0], [210.0, 0.0, 260.0, 12.0]]
        );
        assert_eq!(page.find(&q, 1).len(), 1);
        assert!(page.find(&Query::new("worlds").unwrap(), 10).is_empty());
    }

    #[test]
    fn matches_do_not_overlap() {
        let page = page("aaaa");
        assert_eq!(page.find(&Query::new("aa").unwrap(), 10).len(), 2);
    }

    #[test]
    fn boxes_merge_per_line() {
        let b = |x: f32, y: f32| [x, y, x + 10.0, y + 12.0];
        assert_eq!(
            merge(&[b(0.0, 0.0), b(10.0, 1.0), NO_BOX, b(0.0, 20.0)]),
            vec![[0.0, 0.0, 20.0, 13.0], [0.0, 20.0, 10.0, 32.0]]
        );
        // A turned word: characters one under the other.
        let c = |y: f32| [0.0, y, 12.0, y + 7.0];
        assert_eq!(
            merge(&[c(0.0), c(7.0), c(14.0)]),
            vec![[0.0, 0.0, 12.0, 21.0]]
        );
    }

    #[test]
    fn page_text_is_bounded() {
        let mut page = PageText::default();
        for _ in 0..TEXT_MAX + 10 {
            page.push('a', [0.0, 0.0, 1.0, 1.0]);
        }
        assert_eq!(page.chars.len(), TEXT_MAX);
    }
}
