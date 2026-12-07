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

fn rect_pt(r: PdfRect, page_h: f32) -> RectPt {
    RectPt { x: r.left().value, y: page_h - r.top().value, w: r.width().value, h: r.height().value }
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
        let size = entry.info.pages.get(page as usize).ok_or(CoreError::PageOutOfRange { page, count })?;
        let h = size.height_pt;
        let _g = lock();
        let p = entry.doc.pages().get(page).map_err(|e| CoreError::Corrupt(e.to_string()))?;
        let t = p.text().map_err(|e| CoreError::Corrupt(e.to_string()))?;
        Ok(t.segments().iter().map(|s| TextRun { text: s.text(), rect: rect_pt(s.bounds(), h) }).collect())
    }

    pub fn search(&self, id: DocId, query: &str) -> Result<SearchResult, CoreError> {
        let entry = self.docs.get(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        let mut res = SearchResult { hits: vec![], truncated: false };
        let query = query.trim();
        if query.is_empty() {
            return Ok(res);
        }
        let _g = lock();
        for (i, size) in entry.info.pages.iter().enumerate() {
            let p = entry.doc.pages().get(i as u16).map_err(|e| CoreError::Corrupt(e.to_string()))?;
            let t = p.text().map_err(|e| CoreError::Corrupt(e.to_string()))?;
            let s = t.search(query, &PdfSearchOptions::new()).map_err(|e| CoreError::Corrupt(e.to_string()))?;
            for segs in s.iter(PdfSearchDirection::SearchForward) {
                if res.hits.len() >= MAX_SEARCH_HITS {
                    res.truncated = true;
                    return Ok(res);
                }
                let rects = segs.iter().map(|g| rect_pt(g.bounds(), size.height_pt)).collect();
                res.hits.push(SearchHit { page: i as u16, rects });
            }
        }
        Ok(res)
    }
}
