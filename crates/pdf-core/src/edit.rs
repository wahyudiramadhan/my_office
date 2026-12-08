//! Page edits with undo/redo. Every edit is a full save + reopen: what is shown is what Save writes.
use crate::{
    engine::pdfium,
    store::{lock, pdf_err, read_doc},
    CoreError, DocId, DocInfo, DocStore, FieldValue, NewAnnot,
};
use pdfium_render::prelude::*;

const MAX_STEPS: usize = 20;
const MAX_BYTES: usize = 256 << 20;

pub enum EditOp {
    /// `quarter_turns`: +1 = 90° clockwise, -1 = counter-clockwise; added to the page's current rotation.
    RotatePages { pages: Vec<u16>, quarter_turns: i8 },
    DeletePages { pages: Vec<u16> },
    /// Inserts every page of `bytes` before page `at` (`at == page_count` appends).
    InsertFromBytes { at: u16, bytes: Vec<u8>, password: Option<String> },
    /// `when_ms`: Unix time in ms (pdf-core reads no clock: there is none on wasm32).
    AddAnnot { page: u16, annot: NewAnnot, author: String, when_ms: i64 },
    /// Note and FreeText only. A FreeText is recreated (so PDFium redraws its appearance), which moves it to the
    /// end of the page's /Annots: its index changes.
    SetAnnotText { page: u16, index: u32, text: String },
    DeleteAnnot { page: u16, index: u32 },
    /// `index`: the widget's index in the page's /Annots (`FieldInfo.index`). `name`/`export`: the field's
    /// `FieldInfo.name`/`export`; refused when the widget at (page, index) no longer has them (the form shifted).
    SetField { page: u16, index: u32, name: String, export: String, value: FieldValue },
    /// Empties every field except read-only ones.
    ClearForm,
}

type Snapshot = (u64, Vec<u8>);

/// Undo/redo snapshots of whole-document bytes, tagged with a revision number.
#[derive(Default)]
pub(crate) struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Revision of the entry's current bytes.
    rev: u64,
    last_rev: u64,
    saved_rev: u64,
}

impl History {
    /// History of a document that exists only in memory: dirty from the start, nothing to undo.
    pub(crate) fn unsaved() -> Self {
        Self { rev: 1, last_rev: 1, ..Self::default() }
    }

    fn record(&mut self, old: Vec<u8>) {
        self.undo.push((self.rev, old));
        self.redo.clear();
        self.last_rev += 1;
        self.rev = self.last_rev;
        self.trim();
    }

    /// Drops oldest snapshots until within 20 undo steps and 256 MiB (undo + redo). `is_dirty` is a rev compare, so
    /// dropping the saved snapshot only means it can no longer be reached.
    fn trim(&mut self) {
        let size = |v: &[Snapshot]| v.iter().map(|(_, b)| b.len()).sum::<usize>();
        let mut total = size(&self.undo) + size(&self.redo);
        while self.undo.len() > MAX_STEPS || total > MAX_BYTES {
            let stack = if self.undo.is_empty() { &mut self.redo } else { &mut self.undo };
            if stack.is_empty() {
                break;
            }
            total -= stack.remove(0).1.len();
        }
    }
}

fn corrupt(e: PdfiumError) -> CoreError {
    CoreError::Corrupt(e.to_string())
}

/// Validated, sorted, deduplicated page list.
fn pick(pages: &[u16], count: u16) -> Result<Vec<u16>, CoreError> {
    if pages.is_empty() {
        return Err(CoreError::InvalidEdit("no pages selected".into()));
    }
    if let Some(&page) = pages.iter().find(|&&p| p >= count) {
        return Err(CoreError::PageOutOfRange { page, count });
    }
    let mut v = pages.to_vec();
    v.sort_unstable();
    v.dedup();
    Ok(v)
}

/// Caller holds `lock()`.
fn apply(doc: &mut PdfDocument, op: EditOp, count: u16, src: &[u8], pw: Option<&str>) -> Result<(), CoreError> {
    use PdfPageRenderRotation::*;
    const TURNS: [PdfPageRenderRotation; 4] = [None, Degrees90, Degrees180, Degrees270];
    match op {
        EditOp::RotatePages { pages, quarter_turns } => {
            let v = pick(&pages, count)?;
            if quarter_turns.rem_euclid(4) == 0 {
                return Err(CoreError::InvalidEdit("no rotation".into()));
            }
            for i in v {
                let mut p = doc.pages().get(i).map_err(corrupt)?;
                let cur = p.rotation().map_err(corrupt)?;
                let cur = TURNS.iter().position(|r| *r == cur).unwrap_or(0) as i32;
                p.set_rotation(TURNS[(cur + quarter_turns as i32).rem_euclid(4) as usize]);
            }
        }
        EditOp::DeletePages { pages } => {
            let v = pick(&pages, count)?;
            if v.len() == count as usize {
                return Err(CoreError::InvalidEdit("cannot delete every page".into()));
            }
            for i in v.into_iter().rev() {
                doc.pages().get(i).map_err(corrupt)?.delete().map_err(corrupt)?;
            }
        }
        EditOp::InsertFromBytes { at, bytes, password } => {
            if at > count {
                return Err(CoreError::PageOutOfRange { page: at, count });
            }
            let pw = password.as_deref();
            let src = pdfium().load_pdf_from_byte_vec(bytes, pw).map_err(pdf_err(pw))?;
            let n = src.pages().len();
            if n == 0 {
                return Err(CoreError::InvalidEdit("no pages to insert".into()));
            }
            if count as u32 + n as u32 > u16::MAX as u32 {
                return Err(CoreError::InvalidEdit("too many pages".into()));
            }
            doc.pages_mut().copy_page_range_from_document(&src, 0..=n - 1, at).map_err(corrupt)?;
        }
        op @ (EditOp::SetField { .. } | EditOp::ClearForm) => crate::form::apply(doc, op, pw)?,
        op => crate::annot::apply(doc, op, count, src, pw)?,
    }
    Ok(())
}

impl DocStore {
    /// Applies `op` to a scratch copy, saves, and reopens from the new bytes (same `DocId` and path).
    /// On any error the document and its history are unchanged.
    pub fn edit(&mut self, id: DocId, op: EditOp) -> Result<DocInfo, CoreError> {
        let _g = lock();
        let e = self.docs.get_mut(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        let pw = e.password.as_deref();
        let mut scratch = pdfium().load_pdf_from_byte_slice(&e.bytes, pw).map_err(pdf_err(pw))?;
        apply(&mut scratch, op, e.info.page_count, &e.bytes, pw)?;
        let new = scratch.save_to_bytes().map_err(corrupt)?;
        drop(scratch);
        let (doc, info) = read_doc(id, e.info.path.clone(), new.clone(), pw)?;
        e.doc = doc;
        e.info = info.clone();
        let old = std::mem::replace(&mut e.bytes, new);
        e.history.record(old);
        Ok(info)
    }

    /// `None` when there is nothing to undo.
    pub fn undo(&mut self, id: DocId) -> Result<Option<DocInfo>, CoreError> {
        self.step(id, true)
    }

    /// `None` when there is nothing to redo.
    pub fn redo(&mut self, id: DocId) -> Result<Option<DocInfo>, CoreError> {
        self.step(id, false)
    }

    fn step(&mut self, id: DocId, back: bool) -> Result<Option<DocInfo>, CoreError> {
        let _g = lock();
        let e = self.docs.get_mut(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        let h = &mut e.history;
        let (from, to) = if back { (&mut h.undo, &mut h.redo) } else { (&mut h.redo, &mut h.undo) };
        let Some((rev, bytes)) = from.last() else { return Ok(None) };
        let (doc, info) = read_doc(id, e.info.path.clone(), bytes.clone(), e.password.as_deref())?;
        let rev = *rev;
        let bytes = from.pop().map(|(_, b)| b).unwrap_or_default();
        to.push((h.rev, std::mem::replace(&mut e.bytes, bytes)));
        h.rev = rev;
        h.trim();
        e.doc = doc;
        e.info = info.clone();
        Ok(Some(info))
    }

    pub fn can_undo(&self, id: DocId) -> bool {
        self.docs.get(&id).is_some_and(|e| !e.history.undo.is_empty())
    }

    pub fn can_redo(&self, id: DocId) -> bool {
        self.docs.get(&id).is_some_and(|e| !e.history.redo.is_empty())
    }

    /// Current state differs from the last saved (or opened) one.
    pub fn is_dirty(&self, id: DocId) -> bool {
        self.docs.get(&id).is_some_and(|e| e.history.rev != e.history.saved_rev)
    }

    /// Opened with a password (extract/split output is then not password-protected).
    pub fn has_password(&self, id: DocId) -> bool {
        self.docs.get(&id).is_some_and(|e| e.password.is_some())
    }

    /// The current document bytes (what Save writes).
    pub fn bytes(&self, id: DocId) -> Result<&[u8], CoreError> {
        self.docs.get(&id).map(|e| e.bytes.as_slice()).ok_or(CoreError::UnknownDoc(id.0))
    }

    pub fn mark_saved(&mut self, id: DocId) {
        if let Some(e) = self.docs.get_mut(&id) {
            e.history.saved_rev = e.history.rev;
        }
    }

    /// A new PDF with `pages` (any order, duplicates ignored) in their original order.
    pub fn extract(&self, id: DocId, pages: &[u16]) -> Result<Vec<u8>, CoreError> {
        let e = self.docs.get(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        let list = pick(pages, e.info.page_count)?.iter().map(|p| (p + 1).to_string()).collect::<Vec<_>>().join(",");
        let _g = lock();
        let mut out = pdfium().create_new_pdf().map_err(corrupt)?;
        out.pages_mut().copy_pages_from_document(&e.doc, &list, 0).map_err(corrupt)?;
        out.save_to_bytes().map_err(corrupt)
    }

    /// Cuts before every page in `starts` (0 ignored, deduplicated, sorted): 10 pages, `[3, 7]` → 0–2, 3–6, 7–9.
    pub fn split(&self, id: DocId, starts: &[u16]) -> Result<Vec<Vec<u8>>, CoreError> {
        let count = self.info(id)?.page_count;
        if let Some(&page) = starts.iter().find(|&&p| p >= count) {
            return Err(CoreError::PageOutOfRange { page, count });
        }
        let mut cuts: Vec<u16> = starts.iter().copied().chain([0, count]).collect();
        cuts.sort_unstable();
        cuts.dedup();
        cuts.windows(2).map(|w| self.extract(id, &(w[0]..w[1]).collect::<Vec<_>>())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_caps_steps_and_bytes() {
        let mut h = History::default();
        for _ in 0..25 {
            h.record(vec![0; 10]);
        }
        assert_eq!(h.undo.len(), MAX_STEPS);
        assert_eq!(h.undo[0].0, 5, "oldest dropped first");

        let mut h = History::default();
        for _ in 0..3 {
            h.record(vec![0; 100 << 20]); // calloc'd: cheap until touched
        }
        assert_eq!(h.undo.len(), 2);
        assert_eq!(h.undo[0].0, 1);
        h.record(vec![0; MAX_BYTES + 1]);
        assert!(h.undo.is_empty() && h.rev != h.saved_rev);
    }
}
