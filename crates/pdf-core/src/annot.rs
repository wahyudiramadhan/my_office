//! Annotations: listing, and the edit ops behind `EditOp::{AddAnnot, SetAnnotText, DeleteAnnot}`.
//! API coordinates are displayed-page (R0) pt, top-left origin, like `text_layer`.
use crate::{
    engine::pdfium,
    store::lock,
    text::{pt_rect, pt_xy, rect_pt},
    CoreError, DocId, DocStore, EditOp, RectPt,
};
use chrono::{DateTime, NaiveDate, Utc};
use pdfium_render::prelude::*;

pub type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkupStyle {
    Highlight,
    Underline,
    StrikeOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotKind {
    Note,
    Highlight,
    Underline,
    StrikeOut,
    Squiggly,
    Ink,
    Square,
    FreeText,
    Stamp,
    /// A Stamp whose /Contents is "Signature".
    Signature,
    Other,
}

/// A signature's artwork. Stroke points are normalised (0..=1) within the signature box, top-left origin.
#[derive(Clone, Debug, PartialEq)]
pub enum SignatureArt {
    Strokes(Vec<Vec<(f32, f32)>>),
    Typed(String),
}

const SIGNATURE: &str = "Signature";
const INK_BLUE: PdfColor = PdfColor::new(0x1B, 0x3A, 0x8C, 255);

pub enum NewAnnot {
    Note { at: (f32, f32), text: String, color: Rgb },
    Markup { style: MarkupStyle, from: (f32, f32), to: (f32, f32), color: Rgb },
    Ink { points: Vec<(f32, f32)>, color: Rgb },
    Square { rect: RectPt, color: Rgb },
    FreeText { rect: RectPt, text: String, color: Rgb },
    Stamp { at: (f32, f32), label: String, color: Rgb },
    Signature { rect: RectPt, art: SignatureArt },
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnnotInfo {
    pub page: u16,
    /// Index in the page's /Annots.
    pub index: u32,
    pub kind: AnnotKind,
    pub rect: RectPt,
    pub contents: String,
    pub author: String,
    /// Raw "D:…": creation date, else modification date, else empty.
    pub date: String,
    /// /C; `None` when the annotation has none.
    pub color: Option<Rgb>,
}

fn err(e: PdfiumError) -> CoreError {
    CoreError::Corrupt(e.to_string())
}

fn invalid(m: &str) -> CoreError {
    CoreError::InvalidEdit(m.into())
}

fn union(a: RectPt, b: RectPt) -> RectPt {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    RectPt { x, y, w: (a.x + a.w).max(b.x + b.w) - x, h: (a.y + a.h).max(b.y + b.h) - y }
}

/// `r` cut to the displayed page.
fn clamp(p: &PdfPage, r: RectPt) -> RectPt {
    let (pw, ph) = (p.width().value, p.height().value);
    let (x0, y0) = (r.x.clamp(0.0, pw), r.y.clamp(0.0, ph));
    let (x1, y1) = ((r.x + r.w).clamp(0.0, pw), (r.y + r.h).clamp(0.0, ph));
    RectPt { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/// Characters from the one nearest `from` to the one nearest `to` (text order, within 12 pt),
/// one rect per line. Caller holds `lock()`.
fn line_rects(p: &PdfPage, from: (f32, f32), to: (f32, f32)) -> Result<Vec<RectPt>, CoreError> {
    let text = p.text().map_err(err)?;
    let mut boxes = vec![];
    for c in text.chars().iter() {
        // Generated chars (line breaks) have no box or an empty one.
        boxes.push(match c.loose_bounds() {
            Ok(b) => Some(rect_pt(p, b)?).filter(|r| r.w > 0.0 && r.h > 0.0),
            Err(_) => None,
        });
    }
    let nearest = |(x, y): (f32, f32)| {
        boxes
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                let b = b.as_ref()?;
                let dx = (b.x - x).max(x - b.x - b.w).max(0.0);
                let dy = (b.y - y).max(y - b.y - b.h).max(0.0);
                Some((dx.hypot(dy), i))
            })
            .filter(|(d, _)| *d <= 12.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    };
    let (Some(a), Some(b)) = (nearest(from), nearest(to)) else { return Ok(vec![]) };
    let mut out: Vec<RectPt> = vec![];
    for r in boxes[a.min(b)..=a.max(b)].iter().flatten() {
        match out.last_mut() {
            // Centre test: loose boxes (~1.33 em) are taller than normal leading, so plain overlap joins lines.
            Some(l) if (l.y..l.y + l.h).contains(&(r.y + r.h / 2.0)) => *l = union(*l, *r),
            _ => out.push(*r),
        }
    }
    Ok(out)
}

/// /C of every annotation, by page then index. PDFium reads /C only while there is no /AP, so this opens a
/// throwaway copy and overwrites each /AP first (pdfium-render exposes no annotation handles). Caller holds `lock()`.
fn colors(bytes: &[u8], pw: Option<&str>) -> Vec<Vec<Option<Rgb>>> {
    let b = pdfium().bindings();
    let doc = b.FPDF_LoadMemDocument64(bytes, pw);
    if doc.is_null() {
        return vec![];
    }
    let out = (0..b.FPDF_GetPageCount(doc))
        .map(|i| {
            let page = b.FPDF_LoadPage(doc, i);
            if page.is_null() {
                return vec![];
            }
            let v = (0..b.FPDFPage_GetAnnotCount(page))
                .map(|j| {
                    let a = b.FPDFPage_GetAnnot(page, j);
                    if a.is_null() {
                        return None;
                    }
                    b.FPDFAnnot_SetStringValue_str(a, "AP", "");
                    let (mut r, mut g, mut bl, mut al) = (0, 0, 0, 0);
                    // 0 = FPDFANNOT_COLORTYPE_Color (/C); pdfium-render keeps its bindgen constants private.
                    let ok = b.is_true(b.FPDFAnnot_GetColor(a, 0, &mut r, &mut g, &mut bl, &mut al));
                    b.FPDFPage_CloseAnnot(a);
                    ok.then_some([r as u8, g as u8, bl as u8])
                })
                .collect();
            b.FPDF_ClosePage(page);
            v
        })
        .collect();
    b.FPDF_CloseDocument(doc);
    out
}

/// Sets bounds, author, both dates and color. Before any AP objects: PDFium refuses /C once an AP exists.
fn meta(a: &mut impl PdfPageAnnotationCommon, bounds: PdfRect, author: &str, when: DateTime<Utc>, c: Rgb) -> Result<(), CoreError> {
    a.set_bounds(bounds).map_err(err)?;
    a.set_creator(author).map_err(err)?;
    a.set_creation_date(when).map_err(err)?;
    a.set_modification_date(when).map_err(err)?;
    a.set_stroke_color(PdfColor::new(c[0], c[1], c[2], 255)).map_err(err)
}

/// "D:YYYYMMDDHHmmSS…" -> UTC.
// shortcut: ignores the timezone suffix (ours are always UTC), so a foreign FreeText date may shift on SetAnnotText
fn parse_date(s: &str) -> Option<DateTime<Utc>> {
    let d = s.strip_prefix("D:").unwrap_or(s);
    let n = |r: std::ops::Range<usize>, def: u32| d.get(r).map_or(Some(def), |v| v.parse().ok());
    let date = NaiveDate::from_ymd_opt(n(0..4, 0)? as i32, n(4..6, 1)?, n(6..8, 1)?)?;
    Some(date.and_hms_opt(n(8..10, 0)?, n(10..12, 0)?, n(12..14, 0)?)?.and_utc())
}

fn add(doc: &mut PdfDocument, page: u16, annot: NewAnnot, author: &str, when: DateTime<Utc>) -> Result<(), CoreError> {
    let font = doc.fonts_mut().helvetica_bold();
    let mut p = doc.pages().get(page).map_err(err)?;
    let user = |r: RectPt| pt_rect(&p, clamp(&p, r));
    match annot {
        NewAnnot::Note { at, text, color } => {
            let b = user(RectPt { x: at.0, y: at.1, w: 20.0, h: 20.0 })?;
            meta(&mut p.annotations_mut().create_text_annotation(&text).map_err(err)?, b, author, when, color)?;
        }
        NewAnnot::Markup { style, from, to, color } => {
            let rects = line_rects(&p, from, to)?;
            let Some(&first) = rects.first() else { return Err(invalid("no text there")) };
            let b = pt_rect(&p, rects.iter().fold(first, |a, r| union(a, *r)))?;
            let mut quads = vec![];
            for r in &rects {
                let u = pt_rect(&p, *r)?;
                let (l, t, rt, bt) = (u.left(), u.top(), u.right(), u.bottom());
                // Zigzag (TL, TR, BL, BR): PdfQuadPoints::from_rect gives a degenerate AP.
                quads.push(PdfQuadPoints::new(l, t, rt, t, l, bt, rt, bt));
            }
            macro_rules! mk {
                ($create:ident) => {{
                    let mut a = p.annotations_mut().$create().map_err(err)?;
                    meta(&mut a, b, author, when, color)?;
                    for q in quads {
                        a.attachment_points_mut().create_attachment_point_at_end(q).map_err(err)?;
                    }
                }};
            }
            match style {
                MarkupStyle::Highlight => mk!(create_highlight_annotation),
                MarkupStyle::Underline => mk!(create_underline_annotation),
                MarkupStyle::StrikeOut => mk!(create_strikeout_annotation),
            }
        }
        NewAnnot::Ink { points, color } => {
            if points.len() < 2 {
                return Err(invalid("stroke too short"));
            }
            let bbox = points.iter().fold(RectPt { x: points[0].0, y: points[0].1, w: 0.0, h: 0.0 }, |a, &(x, y)| {
                union(a, RectPt { x, y, w: 0.0, h: 0.0 })
            });
            let b = user(RectPt { x: bbox.x - 2.0, y: bbox.y - 2.0, w: bbox.w + 4.0, h: bbox.h + 4.0 })?;
            let c = PdfColor::new(color[0], color[1], color[2], 255);
            let (x, y) = pt_xy(&p, points[0].0, points[0].1)?;
            let mut path = PdfPagePathObject::new(doc, x, y, Some(c), Some(PdfPoints::new(2.0)), None).map_err(err)?;
            for &(x, y) in &points[1..] {
                let (x, y) = pt_xy(&p, x, y)?;
                path.line_to(x, y).map_err(err)?;
            }
            let mut a = p.annotations_mut().create_ink_annotation().map_err(err)?;
            meta(&mut a, b, author, when, color)?;
            a.objects_mut().add_path_object(path).map_err(err)?;
        }
        NewAnnot::Square { rect, color } | NewAnnot::FreeText { rect, color, .. } => {
            let r = clamp(&p, rect);
            if r.w < 4.0 || r.h < 4.0 {
                return Err(invalid("too small"));
            }
            let b = pt_rect(&p, r)?;
            match annot {
                NewAnnot::FreeText { text, .. } => {
                    meta(&mut p.annotations_mut().create_free_text_annotation(&text).map_err(err)?, b, author, when, color)?
                }
                _ => meta(&mut p.annotations_mut().create_square_annotation().map_err(err)?, b, author, when, color)?,
            }
        }
        NewAnnot::Signature { rect, art } => {
            let r = clamp(&p, rect);
            let empty = match &art {
                SignatureArt::Strokes(v) => v.iter().all(|s| s.len() < 2),
                SignatureArt::Typed(t) => t.trim().is_empty(),
            };
            if empty || r.w < 4.0 || r.h < 4.0 {
                return Err(invalid("empty signature"));
            }
            let b = pt_rect(&p, r)?;
            let mut paths = vec![];
            if let SignatureArt::Strokes(strokes) = &art {
                for st in strokes.iter().filter(|s| s.len() >= 2) {
                    let at = |&(x, y): &(f32, f32)| pt_xy(&p, r.x + x.clamp(0.0, 1.0) * r.w, r.y + y.clamp(0.0, 1.0) * r.h);
                    let (x, y) = at(&st[0])?;
                    let mut path = PdfPagePathObject::new(doc, x, y, Some(INK_BLUE), Some(PdfPoints::new(1.5)), None).map_err(err)?;
                    for q in &st[1..] {
                        let (x, y) = at(q)?;
                        path.line_to(x, y).map_err(err)?;
                    }
                    paths.push(path);
                }
            }
            let ti = doc.fonts_mut().times_italic();
            let mut a = p.annotations_mut().create_stamp_annotation().map_err(err)?;
            a.set_contents(SIGNATURE).map_err(err)?;
            meta(&mut a, b, author, when, [0x1B, 0x3A, 0x8C])?;
            for path in paths {
                a.objects_mut().add_path_object(path).map_err(err)?;
            }
            if let SignatureArt::Typed(t) = &art {
                // Built detached and added last: PDFium only writes an annotation object's state as of its insertion.
                let mut o = PdfPageTextObject::new(doc, t.trim(), ti, PdfPoints::new(r.h * 0.6)).map_err(err)?;
                o.set_fill_color(INK_BLUE).map_err(err)?;
                // Upright as displayed: undo the page's /Rotate (user space turns clockwise by it on screen).
                let rot = p.rotation().map_err(err)?.as_degrees();
                if rot != 0.0 {
                    o.rotate_counter_clockwise_degrees(rot).map_err(err)?;
                }
                let ob = o.bounds().map_err(err)?;
                let k = (b.width().value / ob.width().value).min(b.height().value / ob.height().value).min(1.0);
                if k < 1.0 {
                    o.scale(k, k).map_err(err)?;
                }
                let ob = o.bounds().map_err(err)?;
                let dx = (b.left() + b.width() / 2.0) - (ob.left() + ob.width() / 2.0);
                let dy = (b.bottom() + b.height() / 2.0) - (ob.bottom() + ob.height() / 2.0);
                o.translate(dx, dy).map_err(err)?;
                a.objects_mut().add_text_object(o).map_err(err)?;
            }
        }
        NewAnnot::Stamp { at, label, color } => {
            let b = user(RectPt { x: at.0 - 75.0, y: at.1 - 20.0, w: 150.0, h: 40.0 })?;
            let c = PdfColor::new(color[0], color[1], color[2], 255);
            let mut a = p.annotations_mut().create_stamp_annotation().map_err(err)?;
            a.set_contents(&label).map_err(err)?; // before meta: every string set rewrites /M with the clock
            meta(&mut a, b, author, when, color)?;
            // shortcut: drawn in user space, so on a /Rotate page the label turns with the page and may overflow
            // a 150 pt box when long; measure/rotate the text if stamps on rotated pages matter
            a.objects_mut().create_path_object_rect(b, Some(c), Some(PdfPoints::new(2.0)), None).map_err(err)?;
            let y = b.bottom() + (b.height() - PdfPoints::new(13.0)) / 2.0;
            a.objects_mut()
                .create_text_object(b.left() + PdfPoints::new(8.0), y, &label, font, PdfPoints::new(18.0))
                .map_err(err)?;
        }
    }
    Ok(())
}

/// Runs an annotation op on a scratch document (caller holds `lock()`), then writes the page's /AP.
/// `src`/`pw`: the bytes `doc` was loaded from.
pub(crate) fn apply(doc: &mut PdfDocument, op: EditOp, count: u16, src: &[u8], pw: Option<&str>) -> Result<(), CoreError> {
    let no_such = || invalid("no such annotation");
    let page = match op {
        EditOp::AddAnnot { page, annot, author, when_ms } => {
            if page >= count {
                return Err(CoreError::PageOutOfRange { page, count });
            }
            let when = DateTime::from_timestamp_millis(when_ms).ok_or_else(|| invalid("bad time"))?;
            add(doc, page, annot, &author, when)?;
            page
        }
        EditOp::SetAnnotText { page, index, text } => {
            let mut p = doc.pages().get(page).map_err(|_| no_such())?;
            let mut a = p.annotations().get(index as usize).map_err(|_| no_such())?;
            match a.annotation_type() {
                PdfPageAnnotationType::Text => a.set_contents(&text).map_err(err)?,
                PdfPageAnnotationType::FreeText => {
                    // Recreated so PDFium regenerates the AP for the new text.
                    let color = colors(src, pw).get(page as usize).and_then(|v| v.get(index as usize)).copied().flatten();
                    let bounds = a.bounds().map_err(err)?;
                    let author = a.creator().unwrap_or_default();
                    let created = a.creation_date().and_then(|d| parse_date(&d));
                    let modified = a.modification_date().and_then(|d| parse_date(&d));
                    p.annotations_mut().delete_annotation(a).map_err(err)?;
                    let mut n = p.annotations_mut().create_free_text_annotation(&text).map_err(err)?;
                    n.set_bounds(bounds).map_err(err)?;
                    n.set_creator(&author).map_err(err)?;
                    if let Some(c) = color {
                        n.set_stroke_color(PdfColor::new(c[0], c[1], c[2], 255)).map_err(err)?;
                    }
                    if let Some(d) = created {
                        n.set_creation_date(d).map_err(err)?;
                    }
                    if let Some(d) = modified {
                        n.set_modification_date(d).map_err(err)?;
                    }
                }
                _ => return Err(invalid("not editable")),
            }
            page
        }
        EditOp::DeleteAnnot { page, index } => {
            let mut p = doc.pages().get(page).map_err(|_| no_such())?;
            let a = p.annotations().get(index as usize).map_err(|_| no_such())?;
            p.annotations_mut().delete_annotation(a).map_err(err)?;
            page
        }
        _ => unreachable!("not an annotation op"),
    };
    // Most subtypes only get a written /AP after an annotation render (Task 1 spike).
    let cfg = PdfRenderConfig::new().set_target_size(100, 100).render_annotations(true);
    doc.pages().get(page).map_err(err)?.render_with_config(&cfg).map_err(err)?;
    Ok(())
}

impl DocStore {
    /// Every page's annotations, by page then index; Link, Widget and Popup skipped.
    pub fn annotations(&self, id: DocId) -> Result<Vec<AnnotInfo>, CoreError> {
        use PdfPageAnnotationType as T;
        let e = self.docs.get(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        let _g = lock();
        let colors = colors(&e.bytes, e.password.as_deref());
        let mut out = vec![];
        for (pi, p) in e.doc.pages().iter().enumerate() {
            for (i, a) in p.annotations().iter().enumerate() {
                let kind = match a.annotation_type() {
                    T::Link | T::Widget | T::XfaWidget | T::Popup => continue,
                    T::Text => AnnotKind::Note,
                    T::Highlight => AnnotKind::Highlight,
                    T::Underline => AnnotKind::Underline,
                    T::Strikeout => AnnotKind::StrikeOut,
                    T::Squiggly => AnnotKind::Squiggly,
                    T::Ink => AnnotKind::Ink,
                    T::Square => AnnotKind::Square,
                    T::FreeText => AnnotKind::FreeText,
                    T::Stamp if a.contents().as_deref() == Some(SIGNATURE) => AnnotKind::Signature,
                    T::Stamp => AnnotKind::Stamp,
                    _ => AnnotKind::Other,
                };
                out.push(AnnotInfo {
                    page: pi as u16,
                    index: i as u32,
                    kind,
                    rect: rect_pt(&p, a.bounds().map_err(err)?)?,
                    contents: a.contents().unwrap_or_default(),
                    author: a.creator().unwrap_or_default(),
                    date: a.creation_date().or_else(|| a.modification_date()).unwrap_or_default(),
                    color: colors.get(pi).and_then(|v| v.get(i)).copied().flatten(),
                });
            }
        }
        Ok(out)
    }

    /// One rect per text line from the character nearest `from` to the one nearest `to` (empty: no text there).
    pub fn markup_rects(&self, id: DocId, page: u16, from: (f32, f32), to: (f32, f32)) -> Result<Vec<RectPt>, CoreError> {
        let e = self.docs.get(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        let count = e.info.page_count;
        if page >= count {
            return Err(CoreError::PageOutOfRange { page, count });
        }
        let _g = lock();
        line_rects(&e.doc.pages().get(page).map_err(err)?, from, to)
    }
}
