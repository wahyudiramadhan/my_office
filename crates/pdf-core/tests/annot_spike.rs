//! Task 1 spike (annotations): does each pdfium-render annotation get an /AP /N after save_to_bytes,
//! with or without rendering the page (FPDF_ANNOT) first?
mod common;
use common::{fixture, lib_dir};
use lopdf::Document;
use pdfium_render::prelude::*;
use std::sync::{Mutex, MutexGuard, OnceLock};

static LOCK: Mutex<()> = Mutex::new(());
static PDFIUM: OnceLock<Pdfium> = OnceLock::new();

fn pdfium() -> (MutexGuard<'static, ()>, &'static Pdfium) {
    let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = PDFIUM.get_or_init(|| {
        Pdfium::new(Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&lib_dir())).unwrap())
    });
    (g, p)
}

/// (Subtype, has /AP /N) for every annotation on page 0.
fn ap_report(bytes: &[u8]) -> Vec<(String, bool)> {
    let doc = Document::load_mem(bytes).unwrap();
    let page = doc.page_iter().next().unwrap();
    let page = doc.get_dictionary(page).unwrap();
    let Ok(annots) = page.get(b"Annots").and_then(|o| doc.dereference(o).map(|(_, o)| o)).and_then(|o| o.as_array()) else {
        return vec![];
    };
    annots
        .iter()
        .map(|a| {
            let d = doc.dereference(a).unwrap().1.as_dict().unwrap();
            let sub = String::from_utf8_lossy(d.get(b"Subtype").unwrap().as_name().unwrap()).into_owned();
            // /AP /N must resolve to a stream with non-empty decoded content (an empty AP is as bad as none).
            let ap = d
                .get(b"AP")
                .ok()
                .and_then(|o| doc.dereference(o).ok())
                .and_then(|(_, o)| o.as_dict().ok())
                .and_then(|ap| ap.get(b"N").ok())
                .and_then(|n| doc.dereference(n).ok())
                .and_then(|(_, o)| o.as_stream().ok())
                .map(|s| !s.decompressed_content().unwrap_or_else(|_| s.content.clone()).is_empty())
                .unwrap_or(false);
            (sub, ap)
        })
        .collect()
}

const RED: PdfColor = PdfColor::new(255, 0, 0, 255);
const YELLOW: PdfColor = PdfColor::new(255, 255, 0, 255);

// PDFium reads quad corners zigzag (top-left, top-right, bottom-left, bottom-right);
// PdfQuadPoints::from_rect writes them counter-clockwise, which yields a degenerate AP.
fn text_line() -> PdfQuadPoints {
    let p = PdfPoints::new;
    PdfQuadPoints::new(p(72.0), p(785.0), p(300.0), p(785.0), p(72.0), p(755.0), p(300.0), p(755.0))
}

type Case = fn(&mut PdfDocument, PdfFontToken) -> PdfRect;

fn rect(x: f32, y: f32, w: f32, h: f32) -> PdfRect {
    PdfRect::new_from_values(y, x, y + h, x + w)
}

fn markup(doc: &mut PdfDocument, kind: &str) -> PdfRect {
    let mut page = doc.pages().get(0).unwrap();
    let q = text_line();
    let bounds = rect(72.0, 755.0, 228.0, 30.0);
    macro_rules! mk {
        ($c:ident) => {{
            let mut a = page.annotations_mut().$c().unwrap();
            a.attachment_points_mut().create_attachment_point_at_end(q).unwrap();
            a.set_bounds(bounds).unwrap();
            a.set_stroke_color(YELLOW).unwrap();
        }};
    }
    match kind {
        "highlight" => mk!(create_highlight_annotation),
        "underline" => mk!(create_underline_annotation),
        _ => mk!(create_strikeout_annotation),
    }
    bounds
}

fn cases() -> Vec<(&'static str, Case)> {
    vec![
        ("text_note", |doc, _| {
            let mut page = doc.pages().get(0).unwrap();
            let mut a = page.annotations_mut().create_text_annotation("Halo").unwrap();
            let b = rect(100.0, 700.0, 20.0, 20.0);
            a.set_bounds(b).unwrap();
            b
        }),
        ("highlight", |d, _| markup(d, "highlight")),
        ("underline", |d, _| markup(d, "underline")),
        ("strikeout", |d, _| markup(d, "strikeout")),
        ("ink", |doc, _| {
            let mut page = doc.pages().get(0).unwrap();
            let mut a = page.annotations_mut().create_ink_annotation().unwrap();
            let b = rect(100.0, 600.0, 100.0, 50.0);
            a.set_bounds(b).unwrap();
            a.objects_mut()
                .create_path_object_line(PdfPoints::new(100.0), PdfPoints::new(600.0), PdfPoints::new(200.0), PdfPoints::new(650.0), RED, PdfPoints::new(2.0))
                .unwrap();
            b
        }),
        ("square", |doc, _| {
            let mut page = doc.pages().get(0).unwrap();
            let mut a = page.annotations_mut().create_square_annotation().unwrap();
            let b = rect(100.0, 500.0, 100.0, 50.0);
            a.set_bounds(b).unwrap();
            a.set_stroke_color(RED).unwrap();
            b
        }),
        ("free_text", |doc, _| {
            let mut page = doc.pages().get(0).unwrap();
            let mut a = page.annotations_mut().create_free_text_annotation("Kotak teks").unwrap();
            let b = rect(100.0, 400.0, 150.0, 40.0);
            a.set_bounds(b).unwrap();
            b
        }),
        ("stamp", |doc, font| {
            let mut page = doc.pages().get(0).unwrap();
            let mut a = page.annotations_mut().create_stamp_annotation().unwrap();
            let b = rect(100.0, 300.0, 120.0, 40.0);
            a.set_bounds(b).unwrap();
            a.objects_mut().create_path_object_rect(b, Some(RED), Some(PdfPoints::new(1.0)), None).unwrap();
            a.objects_mut()
                .create_text_object(PdfPoints::new(106.0), PdfPoints::new(312.0), "APPROVED", font, PdfPoints::new(18.0))
                .unwrap();
            b
        }),
    ]
}

fn render(page: &PdfPage, w: i32, h: i32) -> Vec<u8> {
    let cfg = PdfRenderConfig::new().set_target_size(w, h).set_clear_color(PdfColor::WHITE).render_annotations(true);
    page.render_with_config(&cfg).unwrap().as_rgba_bytes()
}

/// Pixels inside `b` (PDF points) that differ from `base`, rendering the saved bytes at 200 dpi.
fn changed_px(p: &Pdfium, bytes: Vec<u8>, base: &[u8], b: PdfRect) -> usize {
    let doc = p.load_pdf_from_byte_vec(bytes, None).unwrap();
    let page = doc.pages().get(0).unwrap();
    let k = 200.0 / 72.0;
    let (w, h) = ((page.width().value * k) as i32, (page.height().value * k) as i32);
    let px = render(&page, w, h);
    let (x0, x1) = ((b.left().value * k) as usize, (b.right().value * k) as usize);
    let (y0, y1) = (((page.height().value - b.top().value) * k) as usize, ((page.height().value - b.bottom().value) * k) as usize);
    let mut n = 0;
    for y in y0..y1.min(h as usize) {
        for x in x0..x1.min(w as usize) {
            let i = (y * w as usize + x) * 4;
            if px[i..i + 3] != base[i..i + 3] {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn annotation_appearance_streams() {
    let (_g, p) = pdfium();
    let base_doc = p.load_pdf_from_file(&fixture("hello-3p.pdf"), None).unwrap();
    let bp = base_doc.pages().get(0).unwrap();
    let k = 200.0 / 72.0;
    let base = render(&bp, (bp.width().value * k) as i32, (bp.height().value * k) as i32);

    eprintln!("{:<10} | AP no-render | AP render | drawn(no) | drawn(render)", "type");
    for (name, build) in cases() {
        let mut row = vec![];
        for with_render in [false, true] {
            let mut doc = p.load_pdf_from_file(&fixture("hello-3p.pdf"), None).unwrap();
            let font = doc.fonts_mut().helvetica_bold();
            let b = build(&mut doc, font);
            if with_render {
                let page = doc.pages().get(0).unwrap();
                render(&page, 100, 100);
            }
            let bytes = doc.save_to_bytes().unwrap();
            let rep = ap_report(&bytes);
            assert_eq!(rep.len(), 1, "{name}: {rep:?}");
            row.push((rep[0].1, changed_px(p, bytes, &base, b)));
        }
        eprintln!("{name:<10} | {:<12} | {:<9} | {:<9} | {}", row[0].0, row[1].0, row[0].1, row[1].1);
        // Observed: Ink/Stamp get /AP from their objects; every other type only after a FPDF_ANNOT render
        // (FreeText included, so no Stamp fallback is needed). Reopened files draw the annotation either way.
        assert_eq!(row[0].0, matches!(name, "ink" | "stamp"), "{name}: AP without render");
        assert!(row[1].0, "{name}: AP after render");
        // Floors sit well under observed counts (see table); highlight's 45k vs 79 px catches degenerate quads.
        let min = match name { "highlight" => 10_000, "free_text" | "stamp" | "text_note" | "square" => 1_000, _ => 500 };
        assert!(row[0].1 > min && row[1].1 > min, "{name}: drawn px below {min}");
    }
}
