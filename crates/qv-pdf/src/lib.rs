// SPDX-License-Identifier: AGPL-3.0-or-later

//! PDF previews (0003 §6.4, plan 0086): opens a bounded PDF held in protected
//! memory and renders one page at a time to PNG with `hayro`, a pure-Rust
//! renderer. No script engine, plugin, system font, file or network access.
//!
//! Everything parsed here is hostile. The caller verifies the content hash
//! first; this crate bounds the size, the pages exposed and the pixels per
//! page, and turns panics inside the renderer into errors. It holds no key
//! and knows nothing about sessions or attachments. The plaintext and the
//! page images live in [`SecretBytes`]; the renderer's own intermediates
//! (decompressed streams, glyph caches) are ordinary heap, cleaned up on a
//! best-effort basis only (0008 §4.4).
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::{DecryptionError, LoadPdfError, Pdf};
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings};
pub use qv_crypto::SecretBytes;
pub use text::{PageText, QUERY_MAX, Query, TEXT_MAX};
use zeroize::{Zeroize, Zeroizing};

mod text;

/// Largest PDF opened.
pub const PDF_MAX: usize = 64 * 1024 * 1024;
/// Pages a document exposes at most.
pub const PAGES_MAX: usize = 2_000;
/// Render widths are multiples of this, from it up to [`WIDTH_MAX`].
pub const WIDTH_STEP: u32 = 256;
/// The widest page render.
pub const WIDTH_MAX: u32 = 4_096;
/// Pixels per rendered page at most (3,072 × 4,096).
pub const PIXELS_MAX: u64 = 12_582_912;
/// The largest page side reported, in points (the PDF limit, 200 inches).
const SIDE_MAX: f32 = 14_400.0;
/// The longest side of a rendered page, in pixels. The rasterizer rounds
/// sides up to its 4-pixel tiles in `u16` and panics past 65,532.
const SIDE_PX_MAX: f64 = 16_384.0;

/// Why a PDF or a page cannot be shown. Carries no content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfError {
    /// Larger than [`PDF_MAX`].
    TooLarge,
    /// Needs a password.
    Protected,
    /// Not a readable PDF, or one the renderer gave up on.
    Damaged,
    /// No such page.
    NoPage,
    /// Not an allowed render width.
    BadWidth,
    /// This page could not be rendered.
    RenderFailed,
}

/// A page's size in PDF points after its rotation, each side clamped to
/// 1..=14,400.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageSize {
    /// Width in points.
    pub width: u16,
    /// Height in points.
    pub height: u16,
}

/// The plaintext, lent to the renderer without a copy.
struct Plain(SecretBytes);
impl AsRef<[u8]> for Plain {
    fn as_ref(&self) -> &[u8] {
        self.0.expose_secret()
    }
}

/// An opened PDF: its plaintext in protected memory and its page sizes.
/// No `Debug`.
pub struct Document {
    data: Arc<Plain>,
    pdf: Pdf,
    sizes: Vec<PageSize>,
    total: usize,
    /// A contained panic left the parser in a state it could not be
    /// rebuilt from; nothing more renders.
    broken: bool,
}

// Previews share the open document with the media scheme's threads.
const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<Document>();
};

/// Runs renderer code, turning a panic into `failed`.
fn contained<T>(failed: PdfError, f: impl FnOnce() -> Result<T, PdfError>) -> Result<T, PdfError> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(Err(failed))
}

/// Whether `(w, h)` points is a usable page size.
fn usable((w, h): (f32, f32)) -> bool {
    w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0
}

/// Pixel size for a page of `w × h` points rendered `width` pixels wide:
/// the height follows the aspect ratio, then both sides shrink together
/// to fit [`PIXELS_MAX`] and [`SIDE_PX_MAX`].
fn pixels(width: u32, (w, h): (f32, f32)) -> (u16, u16) {
    let (w, h) = (f64::from(w), f64::from(h));
    let mut px_w = f64::from(width);
    let mut px_h = (px_w * h / w).ceil().max(1.0);
    let area = px_w * px_h;
    let mut shrink = (PIXELS_MAX as f64 / area).sqrt().min(1.0);
    shrink = shrink.min(SIDE_PX_MAX / px_h);
    if shrink < 1.0 {
        px_w = (px_w * shrink).floor().max(1.0);
        px_h = (px_h * shrink).floor().max(1.0);
    }
    // Both are in 1..=16,384 here; `as` saturates in any case.
    (px_w as u16, px_h as u16)
}

impl Document {
    /// Opens a PDF: checks the length first, then parses its
    /// cross-reference table and page tree.
    pub fn open(plain: SecretBytes) -> Result<Self, PdfError> {
        if plain.len() > PDF_MAX {
            return Err(PdfError::TooLarge);
        }
        if plain.is_empty() {
            return Err(PdfError::Damaged);
        }
        let data = Arc::new(Plain(plain));
        contained(PdfError::Damaged, move || {
            let pdf = Pdf::new(Arc::clone(&data)).map_err(|e| match e {
                LoadPdfError::Decryption(DecryptionError::PasswordProtected) => PdfError::Protected,
                _ => PdfError::Damaged,
            })?;
            let pages = pdf.pages();
            let total = pages.len();
            if total == 0 {
                return Err(PdfError::Damaged);
            }
            let clamp = |v: f32| v.round().clamp(1.0, SIDE_MAX) as u16;
            let sizes = pages
                .iter()
                .take(PAGES_MAX)
                .map(|page| match page.render_dimensions() {
                    d if usable(d) => PageSize {
                        width: clamp(d.0),
                        height: clamp(d.1),
                    },
                    // US Letter stands in; rendering it fails.
                    _ => PageSize {
                        width: 612,
                        height: 792,
                    },
                })
                .collect();
            Ok(Self {
                data,
                pdf,
                sizes,
                total,
                broken: false,
            })
        })
    }

    /// The pages exposed, at most [`PAGES_MAX`].
    pub fn pages(&self) -> &[PageSize] {
        &self.sizes
    }

    /// The document's real page count.
    pub fn total_pages(&self) -> usize {
        self.total
    }

    /// Renders page `index` `width` pixels wide (a multiple of
    /// [`WIDTH_STEP`] up to [`WIDTH_MAX`]) on white, as PNG.
    ///
    /// A panic in the renderer fails this page only: the parser's shared
    /// caches may be left half-updated, so the document is parsed again
    /// from its protected buffer before the next page.
    pub fn render_png(&mut self, index: usize, width: u32) -> Result<SecretBytes, PdfError> {
        if index >= self.sizes.len() {
            return Err(PdfError::NoPage);
        }
        if width == 0 || width > WIDTH_MAX || !width.is_multiple_of(WIDTH_STEP) {
            return Err(PdfError::BadWidth);
        }
        self.guarded(|doc| doc.render(index, width))
    }

    /// The text of page `index` with each character's box, for Find
    /// (plan 0087). Panics are handled as in [`Self::render_png`].
    pub fn page_text(&mut self, index: usize) -> Result<PageText, PdfError> {
        if index >= self.sizes.len() {
            return Err(PdfError::NoPage);
        }
        self.guarded(|doc| {
            let pages = doc.pdf.pages();
            let page = pages.get(index).ok_or(PdfError::NoPage)?;
            if !usable(page.render_dimensions()) {
                return Err(PdfError::RenderFailed);
            }
            Ok(text::extract(page))
        })
    }

    /// Runs renderer code on the document. After a panic the parser's
    /// shared caches may be half-updated, so the document is parsed again
    /// from its protected buffer; if that fails, nothing more runs.
    fn guarded<T>(&mut self, f: impl FnOnce(&Self) -> Result<T, PdfError>) -> Result<T, PdfError> {
        if self.broken {
            return Err(PdfError::RenderFailed);
        }
        match catch_unwind(AssertUnwindSafe(|| f(self))) {
            Ok(result) => result,
            Err(_) => {
                let data = Arc::clone(&self.data);
                match catch_unwind(AssertUnwindSafe(|| Pdf::new(data))) {
                    Ok(Ok(pdf)) => self.pdf = pdf,
                    _ => self.broken = true,
                }
                Err(PdfError::RenderFailed)
            }
        }
    }

    fn render(&self, index: usize, width: u32) -> Result<SecretBytes, PdfError> {
        {
            let pages = self.pdf.pages();
            let page = pages.get(index).ok_or(PdfError::NoPage)?;
            let dimensions = page.render_dimensions();
            if !usable(dimensions) {
                return Err(PdfError::RenderFailed);
            }
            let (px_w, px_h) = pixels(width, dimensions);
            let transform = Affine::scale_non_uniform(
                f64::from(px_w) / f64::from(dimensions.0),
                f64::from(px_h) / f64::from(dimensions.1),
            ) * page.initial_transform(true).to_kurbo();
            let mut ctx = RenderContext::new(px_w, px_h);
            hayro::render_into(
                page,
                &RenderCache::new(),
                &InterpreterSettings::default(),
                &RenderSettings::default(),
                &mut ctx,
                transform,
            );
            ctx.flush();
            let mut pixmap = Pixmap::new(px_w, px_h);
            ctx.render_with(
                &mut pixmap,
                &mut Resources::default(),
                RasterizerSettings {
                    target_init: TargetInit::Clear(WHITE),
                    ..Default::default()
                },
            );
            drop(ctx);
            let png = encode(&pixmap);
            pixmap.data_as_u8_slice_mut().zeroize();
            png
        }
    }
}

/// Encodes an opaque pixmap as an RGB PNG. The pixels are copied into a
/// protected buffer first; the output buffer is reserved up front so it
/// does not reallocate in the usual case, and is wiped after its copy.
fn encode(pixmap: &Pixmap) -> Result<SecretBytes, PdfError> {
    let (w, h) = (usize::from(pixmap.width()), usize::from(pixmap.height()));
    let rgba = pixmap.data_as_u8_slice();
    let mut rgb = SecretBytes::zeroed(w * h * 3);
    // The background is opaque white, so premultiplied RGBA is plain RGB.
    for (out, px) in rgb
        .expose_secret_mut()
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(rgba.as_chunks::<4>().0)
    {
        out.copy_from_slice(&px[..3]);
    }
    let mut out = Zeroizing::new(Vec::with_capacity(w * h * 3 + h + 4096));
    {
        let mut encoder = png::Encoder::new(
            &mut *out,
            u32::from(pixmap.width()),
            u32::from(pixmap.height()),
        );
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder.write_header().map_err(|_| PdfError::RenderFailed)?;
        writer
            .write_image_data(rgb.expose_secret())
            .map_err(|_| PdfError::RenderFailed)?;
        writer.finish().map_err(|_| PdfError::RenderFailed)?;
    }
    Ok(SecretBytes::take_from(&mut out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_sizes_follow_the_page_and_stay_bounded() {
        assert_eq!(pixels(256, (200.0, 100.0)), (256, 128));
        assert_eq!(pixels(256, (612.0, 792.0)), (256, 332));
        // Over the pixel bound: both sides shrink together.
        let (w, h) = pixels(4096, (100.0, 1000.0));
        assert!(u64::from(w) * u64::from(h) <= PIXELS_MAX);
        assert!((f64::from(h) / f64::from(w) - 10.0).abs() < 0.01);
        // An extreme strip: the height stops at the side bound.
        let (w, h) = pixels(4096, (1.0, 14_400.0));
        assert_eq!(f64::from(h), SIDE_PX_MAX);
        assert!(w >= 1);
        // A very wide page never gets a zero height.
        assert_eq!(pixels(256, (14_400.0, 1.0)), (256, 1));
    }
}
