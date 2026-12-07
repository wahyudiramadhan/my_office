use crate::{store::lock, CoreError, DocId, DocStore};
use pdfium_render::prelude::*;

pub const MAX_SEARCH_HITS: usize = 1000;

/// Points, origin top-left of the unrotated page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RectPt {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub struct OutlineItem {
    pub title: String,
    pub page: Option<u16>,
    pub children: Vec<OutlineItem>,
}

#[derive(Clone)]
pub struct TextRun {
    pub text: String,
    pub rect: RectPt,
}

pub struct SearchHit {
    pub page: u16,
    pub rects: Vec<RectPt>,
}

pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    pub truncated: bool,
}

// Device space of PDFium's own page transform (handles /Rotate and box origin); 1/K pt precision.
const K: f32 = 16.0;

fn device(p: &PdfPage) -> PdfRenderConfig {
    PdfRenderConfig::new().set_target_size((p.width().value * K) as i32, (p.height().value * K) as i32)
}

/// Displayed page (R0) point, pt, top-left origin -> PDF user space.
pub(crate) fn pt_xy(p: &PdfPage, x: f32, y: f32) -> Result<(PdfPoints, PdfPoints), CoreError> {
    p.pixels_to_points((x * K).round() as i32, (y * K).round() as i32, &device(p)).map_err(|e| CoreError::Corrupt(e.to_string()))
}

/// Inverse of `rect_pt`.
pub(crate) fn pt_rect(p: &PdfPage, r: RectPt) -> Result<PdfRect, CoreError> {
    let (x0, y0) = pt_xy(p, r.x, r.y)?;
    let (x1, y1) = pt_xy(p, r.x + r.w, r.y + r.h)?;
    let (x0, y0, x1, y1) = (x0.value, y0.value, x1.value, y1.value);
    Ok(PdfRect::new_from_values(y0.min(y1), x0.min(x1), y0.max(y1), x0.max(x1)))
}

/// PDF user-space rect -> displayed page (R0), pt, top-left origin.
pub(crate) fn rect_pt(p: &PdfPage, r: PdfRect) -> Result<RectPt, CoreError> {
    let cfg = device(p);
    let pt = |x, y| {
        p.points_to_pixels(x, y, &cfg).map_err(|e| CoreError::Corrupt(e.to_string())).map(|(x, y)| (x as f32 / K, y as f32 / K))
    };
    let (x0, y0) = pt(r.left(), r.bottom())?;
    let (x1, y1) = pt(r.right(), r.top())?;
    Ok(RectPt { x: x0.min(x1), y: y0.min(y1), w: (x1 - x0).abs(), h: (y1 - y0).abs() })
}

fn walk(first: Option<PdfBookmark<'_>>) -> Vec<OutlineItem> {
    let mut out = vec![];
    let mut cur = first;
    while let Some(b) = cur {
        out.push(OutlineItem {
            title: b.title().unwrap_or_default(),
            page: b.destination().and_then(|d| d.page_index().ok()),
            children: walk(b.first_child()),
        });
        cur = b.next_sibling();
    }
    out
}

impl DocStore {
    pub fn outline(&self, id: DocId) -> Result<Vec<OutlineItem>, CoreError> {
        let entry = self.docs.get(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        let _g = lock();
        Ok(walk(entry.doc.bookmarks().root()))
    }

    pub fn text_layer(&self, id: DocId, page: u16) -> Result<Vec<TextRun>, CoreError> {
        let entry = self.docs.get(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        let count = entry.info.page_count;
        entry.info.pages.get(page as usize).ok_or(CoreError::PageOutOfRange { page, count })?;
        let _g = lock();
        let p = entry.doc.pages().get(page).map_err(|e| CoreError::Corrupt(e.to_string()))?;
        let t = p.text().map_err(|e| CoreError::Corrupt(e.to_string()))?;
        t.segments().iter().map(|s| Ok(TextRun { text: s.text(), rect: rect_pt(&p, s.bounds())? })).collect()
    }

    pub fn search(&self, id: DocId, query: &str) -> Result<SearchResult, CoreError> {
        let entry = self.docs.get(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        let mut res = SearchResult { hits: vec![], truncated: false };
        let query = query.trim();
        if query.is_empty() {
            return Ok(res);
        }
        let _g = lock();
        for i in 0..entry.info.pages.len() {
            let p = entry.doc.pages().get(i as u16).map_err(|e| CoreError::Corrupt(e.to_string()))?;
            let t = p.text().map_err(|e| CoreError::Corrupt(e.to_string()))?;
            let s = t.search(query, &PdfSearchOptions::new()).map_err(|e| CoreError::Corrupt(e.to_string()))?;
            for segs in s.iter(PdfSearchDirection::SearchForward) {
                if res.hits.len() >= MAX_SEARCH_HITS {
                    res.truncated = true;
                    return Ok(res);
                }
                let rects = segs.iter().map(|g| rect_pt(&p, g.bounds())).collect::<Result<_, _>>()?;
                res.hits.push(SearchHit { page: i as u16, rects });
            }
        }
        Ok(res)
    }
}
