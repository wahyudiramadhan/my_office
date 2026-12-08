use crate::{edit::History, engine::pdfium, CoreError};
use pdfium_render::prelude::*;
use std::{collections::HashMap, path::{Path, PathBuf}, sync::Mutex};

// PDFium is not thread-safe: every call into it (load, query, close) goes through this lock.
static PDFIUM_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn lock() -> std::sync::MutexGuard<'static, ()> {
    PDFIUM_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// A one-page A4 PDF, serialized (for the Home "new document" action).
/// Written by hand: pdfium-render's save aborts on wasm with this PDFium build.
/// Each call gets a distinct trailer /ID, so the web recent list (keyed by SHA-256) keeps every new file.
pub fn blank_a4_pdf() -> Result<Vec<u8>, CoreError> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    // shortcut: no clock on wasm32 (SystemTime panics there), so after a page reload the first blank repeats an
    // earlier session's bytes and the web list merges them; add a time source to pdf-core if that matters
    #[cfg(not(target_arch = "wasm32"))]
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    #[cfg(target_arch = "wasm32")]
    let t = 0u64;
    let id = format!("{t:016x}{:016x}", COUNT.fetch_add(1, Ordering::Relaxed));
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << >> >>",
    ];
    let mut out = String::from("%PDF-1.7\n");
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let xref = out.len();
    out += &format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for off in offsets {
        out += &format!("{off:010} 00000 n \n");
    }
    out += &format!("trailer\n<< /Size {} /Root 1 0 R /ID [<{id}> <{id}>] >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1);
    Ok(out.into_bytes())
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
    /// What `doc` was loaded from (= what Save writes).
    pub(crate) bytes: Vec<u8>,
    /// Kept so every reopen (edit, undo, redo) of an encrypted doc works.
    pub(crate) password: Option<String>,
    pub(crate) history: History,
}

pub(crate) fn pdf_err(password: Option<&str>) -> impl Fn(PdfiumError) -> CoreError + '_ {
    move |e| match e {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
            if password.is_none() { CoreError::PasswordRequired } else { CoreError::WrongPassword }
        }
        e => CoreError::Corrupt(e.to_string()),
    }
}

/// Opens `bytes` and reads its info. Caller holds `lock()`.
pub(crate) fn read_doc(
    id: DocId,
    path: PathBuf,
    bytes: Vec<u8>,
    password: Option<&str>,
) -> Result<(PdfDocument<'static>, DocInfo), CoreError> {
    let doc = pdfium().load_pdf_from_byte_vec(bytes, password).map_err(pdf_err(password))?;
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
    let info = DocInfo { id, path, title, page_count: pages.len() as u16, pages };
    Ok((doc, info))
}

pub struct DocStore {
    pub(crate) next_id: u64,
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
    pub(crate) fn load(&mut self, key: PathBuf, path: PathBuf, bytes: Vec<u8>, password: Option<&str>) -> Result<DocInfo, CoreError> {
        let id = DocId(self.next_id);
        let (doc, info) = read_doc(id, path, bytes.clone(), password)?;
        self.next_id += 1;
        self.by_path.insert(key.clone(), id);
        let password = password.map(str::to_owned);
        self.docs.insert(id, Entry { info: info.clone(), key, doc, bytes, password, history: History::default() });
        Ok(info)
    }

    pub fn close(&mut self, id: DocId) -> Result<(), CoreError> {
        let _g = lock();
        let e = self.docs.remove(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        self.by_path.remove(&e.key);
        Ok(())
    }

    /// `path` is open as a document other than `id` (a path that does not exist is not open).
    pub fn path_open_as_other(&self, id: DocId, path: &Path) -> bool {
        std::fs::canonicalize(path).is_ok_and(|c| self.by_path.get(&c).is_some_and(|&other| other != id))
    }

    /// `path` is open as any document (a path that does not exist is not open).
    pub fn is_path_open(&self, path: &Path) -> bool {
        std::fs::canonicalize(path).is_ok_and(|c| self.by_path.contains_key(&c))
    }

    /// After Save As: `id` now lives at `new` (which must exist), so `open(new)` finds it and `open(old)` reads the old file.
    /// Fails without changing anything if `new` is already open as another document.
    pub fn set_path(&mut self, id: DocId, new: &Path) -> Result<(), CoreError> {
        let canon = std::fs::canonicalize(new).map_err(|e| CoreError::Io(e.to_string()))?;
        if self.by_path.get(&canon).is_some_and(|&other| other != id) {
            return Err(CoreError::Io(format!("{} is already open", canon.display())));
        }
        let e = self.docs.get_mut(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        self.by_path.remove(&e.key);
        self.by_path.insert(canon.clone(), id);
        e.key = canon.clone();
        e.info.path = canon;
        Ok(())
    }

    /// Web Save As: only the shown name changes; the filesystem is not touched.
    pub fn rename(&mut self, id: DocId, name: &str) -> Result<(), CoreError> {
        self.docs.get_mut(&id).ok_or(CoreError::UnknownDoc(id.0))?.info.path = PathBuf::from(name);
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
