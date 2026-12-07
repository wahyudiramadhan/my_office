use crate::{engine::pdfium, CoreError};
use pdfium_render::prelude::*;
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Mutex};

// PDFium is not thread-safe: every call into it (load, query, close) goes through this lock.
static PDFIUM_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn lock() -> std::sync::MutexGuard<'static, ()> {
    PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// A one-page A4 PDF, serialized (for the Home "new document" action).
pub fn blank_a4_pdf() -> Result<Vec<u8>, CoreError> {
    let _g = lock();
    let corrupt = |e: PdfiumError| CoreError::Corrupt(e.to_string());
    let mut doc = pdfium().create_new_pdf().map_err(corrupt)?;
    doc.pages_mut().create_page_at_end(PdfPagePaperSize::a4()).map_err(corrupt)?;
    doc.save_to_bytes().map_err(corrupt)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DocId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSize {
    pub width_pt: f32,
    pub height_pt: f32,
}

#[derive(Clone, Debug)]
pub struct DocInfo {
    pub id: DocId,
    pub path: PathBuf,
    pub title: Option<String>,
    pub page_count: u16,
    pub pages: Vec<PageSize>,
}

pub(crate) struct Entry {
    pub(crate) info: DocInfo,
    key: PathBuf,
    pub(crate) doc: PdfDocument<'static>,
}

pub struct DocStore {
    next_id: u64,
    by_path: HashMap<PathBuf, DocId>,
    pub(crate) docs: HashMap<DocId, Entry>,
}

impl Default for DocStore {
    fn default() -> Self {
        Self::new()
    }
}

impl DocStore {
    pub fn new() -> Self {
        Self { next_id: 1, by_path: HashMap::new(), docs: HashMap::new() }
    }

    pub fn open(&mut self, path: &Path, password: Option<&str>) -> Result<DocInfo, CoreError> {
        let io = |e: std::io::Error| match e.kind() {
            std::io::ErrorKind::NotFound => CoreError::NotFound(path.display().to_string()),
            _ => CoreError::Io(e.to_string()),
        };
        let _g = lock();
        let canon = std::fs::canonicalize(path).map_err(io)?;
        if let Some(e) = self.by_path.get(&canon).and_then(|id| self.docs.get(id)) {
            return Ok(e.info.clone());
        }
        // Whole file in memory: the document survives the source being changed or deleted.
        let bytes = std::fs::read(&canon).map_err(io)?;
        self.load(canon.clone(), canon, bytes, password)
    }

    /// Opens a document already in memory (web: no filesystem). Same bytes + name → same DocId.
    pub fn open_bytes(&mut self, name: &str, bytes: Vec<u8>, password: Option<&str>) -> Result<DocInfo, CoreError> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        bytes.hash(&mut h);
        let key = PathBuf::from(format!("{name}#{}#{:x}", bytes.len(), h.finish()));
        let _g = lock();
        if let Some(e) = self.by_path.get(&key).and_then(|id| self.docs.get(id)) {
            return Ok(e.info.clone());
        }
        self.load(key, PathBuf::from(name), bytes, password)
    }

    /// Caller holds `lock()`.
    fn load(&mut self, key: PathBuf, path: PathBuf, bytes: Vec<u8>, password: Option<&str>) -> Result<DocInfo, CoreError> {
        let doc = pdfium().load_pdf_from_byte_vec(bytes, password).map_err(|e| match e {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                if password.is_none() { CoreError::PasswordRequired } else { CoreError::WrongPassword }
            }
            e => CoreError::Corrupt(e.to_string()),
        })?;
        let pages: Vec<PageSize> = doc
            .pages()
            .iter()
            .map(|p| PageSize { width_pt: p.width().value, height_pt: p.height().value })
            .collect();
        let title = doc
            .metadata()
            .get(PdfDocumentMetadataTagType::Title)
            .map(|t| t.value().to_string())
            .filter(|t| !t.is_empty());
        let id = DocId(self.next_id);
        self.next_id += 1;
        let info = DocInfo { id, path, title, page_count: pages.len() as u16, pages };
        self.by_path.insert(key.clone(), id);
        self.docs.insert(id, Entry { info: info.clone(), key, doc });
        Ok(info)
    }

    pub fn close(&mut self, id: DocId) -> Result<(), CoreError> {
        let _g = lock();
        let e = self.docs.remove(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        self.by_path.remove(&e.key);
        Ok(())
    }

    pub fn info(&self, id: DocId) -> Result<&DocInfo, CoreError> {
        self.docs.get(&id).map(|e| &e.info).ok_or(CoreError::UnknownDoc(id.0))
    }
}

impl Drop for DocStore {
    fn drop(&mut self) {
        let _g = lock();
        self.docs.clear();
    }
}
