// SPDX-License-Identifier: AGPL-3.0-or-later

//! Opening and rendering small hand-written PDFs (plan 0086), and refusing
//! hostile ones.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use qv_pdf::{Document, PAGES_MAX, PDF_MAX, PIXELS_MAX, PageSize, PdfError, SecretBytes};

/// A PDF with the given objects (numbered from 1; object 1 is the catalog)
/// and a correct cross-reference table. `trailer` adds trailer keys.
fn pdf_with(objects: &[String], trailer: &str) -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R {trailer} >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn stream(content: &str) -> String {
    format!(
        "<< /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    )
}

/// Pages with these MediaBoxes (and extra page keys), each drawing a red
/// square of 100 points at the origin.
fn pages(boxes: &[(&str, &str)]) -> Vec<u8> {
    let n = boxes.len();
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + 2 * i)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")),
    ];
    for (i, (media_box, extra)) in boxes.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [{media_box}] /Contents {} 0 R {extra} >>",
            4 + 2 * i
        ));
        objects.push(stream("1 0 0 rg 0 0 100 100 re f"));
    }
    pdf_with(&objects, "")
}

fn secret(bytes: &[u8]) -> SecretBytes {
    SecretBytes::take_from(&mut bytes.to_vec())
}

fn open(bytes: &[u8]) -> Result<Document, PdfError> {
    Document::open(secret(bytes))
}

/// Decodes a PNG to (width, height, RGB pixels).
fn decode(png_bytes: &SecretBytes) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes.expose_secret()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

fn pixel(rgb: &[u8], width: u32, x: u32, y: u32) -> [u8; 3] {
    let at = ((y * width + x) * 3) as usize;
    [rgb[at], rgb[at + 1], rgb[at + 2]]
}

#[test]
fn renders_a_page_as_png_at_the_requested_width() {
    let mut doc = open(&pages(&[("0 0 200 100", "")])).unwrap();
    assert_eq!(doc.total_pages(), 1);
    assert_eq!(
        doc.pages(),
        &[PageSize {
            width: 200,
            height: 100
        }]
    );
    let png_bytes = doc.render_png(0, 256).unwrap();
    assert!(png_bytes.expose_secret().starts_with(b"\x89PNG\r\n\x1a\n"));
    let (w, h, rgb) = decode(&png_bytes);
    assert_eq!((w, h), (256, 128));
    // The red square fills the left half (PDF y grows upwards); the rest
    // is the white background.
    assert_eq!(pixel(&rgb, w, 64, 64), [255, 0, 0]);
    assert_eq!(pixel(&rgb, w, 192, 64), [255, 255, 255]);
    // Rendering is repeatable: the app re-renders evicted pages.
    assert_eq!(
        doc.render_png(0, 256).unwrap().expose_secret(),
        png_bytes.expose_secret()
    );
}

#[test]
fn rotation_swaps_the_page_size() {
    let mut doc = open(&pages(&[("0 0 200 100", "/Rotate 90")])).unwrap();
    assert_eq!(
        doc.pages(),
        &[PageSize {
            width: 100,
            height: 200
        }]
    );
    let (w, h, _) = decode(&doc.render_png(0, 256).unwrap());
    assert_eq!((w, h), (256, 512));
}

#[test]
fn every_page_is_listed_and_rendered_on_its_own() {
    let mut doc = open(&pages(&[
        ("0 0 612 792", ""),
        ("0 0 792 612", ""),
        ("0 0 100 100", ""),
    ]))
    .unwrap();
    assert_eq!(doc.total_pages(), 3);
    assert_eq!(doc.pages().len(), 3);
    assert_eq!(decode(&doc.render_png(1, 512).unwrap()).1, 396);
    assert_eq!(decode(&doc.render_png(2, 256).unwrap()).1, 256);
}

// 0012 §1: Hostile PDF attachments
#[test]
fn large_renders_shrink_to_the_pixel_bound() {
    let mut doc = open(&pages(&[("0 0 100 1000", "")])).unwrap();
    let (w, h, _) = decode(&doc.render_png(0, 4096).unwrap());
    assert!(u64::from(w) * u64::from(h) <= PIXELS_MAX);
    assert!((1000..4096).contains(&w));
}

// 0012 §1: Hostile PDF attachments
#[test]
fn render_requests_are_bounded() {
    let mut doc = open(&pages(&[("0 0 200 100", "")])).unwrap();
    assert_eq!(doc.render_png(1, 256).err(), Some(PdfError::NoPage));
    assert_eq!(
        doc.render_png(usize::MAX, 256).err(),
        Some(PdfError::NoPage)
    );
    for width in [0, 1, 255, 257, 4097, 4352, u32::MAX] {
        assert_eq!(
            doc.render_png(0, width).err(),
            Some(PdfError::BadWidth),
            "{width}"
        );
    }
}

// 0012 §1: Hostile PDF attachments
#[test]
fn malformed_input_is_refused() {
    let valid = pages(&[("0 0 200 100", "")]);
    for bad in [
        &b""[..],
        b"%PDF-",
        b"%PDF-1.7\n",
        b"not a pdf at all",
        b"PK\x03\x04 zip",
        &valid[..valid.len() / 3],
    ] {
        assert!(open(bad).is_err(), "{:?}", String::from_utf8_lossy(bad));
    }
    // Garbage after a header.
    let mut garbage = b"%PDF-1.4\n".to_vec();
    garbage.extend((0..4096u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8));
    assert!(open(&garbage).is_err());
}

// 0012 §1: Hostile PDF attachments
#[test]
fn oversized_input_is_refused_before_parsing() {
    let mut big = SecretBytes::zeroed(PDF_MAX + 1);
    big.expose_secret_mut()[..5].copy_from_slice(b"%PDF-");
    assert_eq!(Document::open(big).err(), Some(PdfError::TooLarge));
}

// 0012 §1: Hostile PDF attachments
#[test]
fn a_password_protected_pdf_is_not_opened() {
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] >>".to_owned(),
        format!(
            "<< /Filter /Standard /V 2 /R 3 /Length 128 /P -4 /O <{}> /U <{}> >>",
            "5a".repeat(32),
            "c3".repeat(32)
        ),
    ];
    let id = "0123456789abcdef0123456789abcdef";
    let bytes = pdf_with(&objects, &format!("/Encrypt 4 0 R /ID [<{id}> <{id}>]"));
    assert_eq!(open(&bytes).err(), Some(PdfError::Protected));
}

// 0012 §1: Hostile PDF attachments
#[test]
fn degenerate_page_boxes_do_not_break_the_document() {
    let mut doc = open(&pages(&[
        ("0 0 0 0", ""),
        ("0 0 -50 -50", ""),
        ("0 0 1e30 1e30", ""),
        ("0 0 1 14400", ""),
        ("0 0 200 100", ""),
    ]))
    .unwrap();
    for size in doc.pages() {
        assert!((1..=14_400).contains(&size.width) && (1..=14_400).contains(&size.height));
    }
    for index in 0..doc.pages().len() {
        // Each page renders within bounds or fails on its own.
        if let Ok(png_bytes) = doc.render_png(index, 4096) {
            let (w, h, _) = decode(&png_bytes);
            assert!(u64::from(w) * u64::from(h) <= PIXELS_MAX);
        }
    }
    // hayro may drop or repair a broken page, but an ordinary page after
    // the broken ones still renders.
    let last = doc.pages().len() - 1;
    assert_eq!(
        doc.pages()[last],
        PageSize {
            width: 200,
            height: 100
        }
    );
    assert!(doc.render_png(last, 256).is_ok());
}

// 0012 §1: Hostile PDF attachments
#[test]
fn only_the_first_pages_are_exposed() {
    let n = PAGES_MAX + 5;
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + i)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")),
    ];
    objects
        .extend((0..n).map(|_| "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] >>".to_owned()));
    let mut doc = open(&pdf_with(&objects, "")).unwrap();
    assert_eq!(doc.total_pages(), n);
    assert_eq!(doc.pages().len(), PAGES_MAX);
    assert_eq!(doc.render_png(PAGES_MAX, 256).err(), Some(PdfError::NoPage));
}

/// A US Letter page showing `content` with Helvetica as /F1 (plan 0087).
fn text_pdf(content: &str, extra: &str) -> Vec<u8> {
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
             /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> {extra} >>"
        ),
        stream(content),
    ];
    pdf_with(&objects, "")
}

fn find(doc: &mut Document, query: &str) -> Vec<Vec<[f32; 4]>> {
    let text = doc.page_text(0).unwrap();
    text.find(&qv_pdf::Query::new(query).unwrap(), 100)
}

#[test]
fn find_locates_words_on_the_page() {
    let mut doc = open(&text_pdf("BT /F1 12 Tf 72 700 Td (Hello World) Tj ET", "")).unwrap();
    let found = find(&mut doc, "WORLD");
    assert_eq!(found.len(), 1);
    let [x0, y0, x1, y1] = found[0][0];
    // Baseline 700 points up is 92 down from the top; "World" follows
    // "Hello " (about 33 points of 12-point Helvetica).
    assert!(
        (95.0..115.0).contains(&x0) && (130.0..150.0).contains(&x1),
        "{x0} {x1}"
    );
    assert!(
        (80.0..86.0).contains(&y0) && (92.0..96.0).contains(&y1),
        "{y0} {y1}"
    );
    assert_eq!(find(&mut doc, "hello world").len(), 1);
    assert!(find(&mut doc, "planet").is_empty());
}

#[test]
fn find_matches_across_lines_and_in_invisible_text() {
    let mut doc = open(&text_pdf(
        "BT /F1 12 Tf 72 700 Td (first line) Tj 0 -20 Td (second line) Tj ET \
         BT 3 Tr /F1 10 Tf 72 400 Td (scanned words) Tj ET",
        "",
    ))
    .unwrap();
    // A line break counts as a space; the match spans two lines.
    let found = find(&mut doc, "line second");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].len(), 2);
    assert_eq!(find(&mut doc, "line").len(), 2);
    // Invisible text (an OCR layer) is found too.
    assert_eq!(find(&mut doc, "scanned").len(), 1);
}

#[test]
fn find_boxes_follow_a_rotated_page() {
    let mut doc = open(&text_pdf(
        "BT /F1 12 Tf 72 700 Td (Hello World) Tj ET",
        "/Rotate 90",
    ))
    .unwrap();
    assert_eq!(
        doc.pages()[0],
        PageSize {
            width: 792,
            height: 612
        }
    );
    let found = find(&mut doc, "world");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].len(), 1, "{:?}", found[0]);
    let [x0, y0, x1, y1] = found[0][0];
    assert!(x0 >= 0.0 && x1 <= 792.0 && y0 >= 0.0 && y1 <= 612.0);
    // Turned a quarter, the word runs down the page.
    assert!(y1 - y0 > x1 - x0, "{:?}", found[0][0]);
}

#[test]
fn a_page_without_text_has_none() {
    let mut doc = open(&pages(&[("0 0 200 100", "")])).unwrap();
    assert!(doc.page_text(0).unwrap().is_empty());
    assert_eq!(doc.page_text(1).err(), Some(PdfError::NoPage));
}
