use crate::page_cache::PageKey;
use pdf_core::{AnnotInfo, CoreError, DocId, DocInfo, DocStore, EditOp, FieldInfo, OutlineItem, RenderedPage, SearchResult, TextRun};
use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
    sync::Arc,
};
#[cfg(not(target_arch = "wasm32"))]
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Condvar, Mutex, MutexGuard,
    },
    thread::JoinHandle,
};

pub enum Request {
    Open { path: PathBuf, password: Option<String> },
    /// Web: the file's bytes (no filesystem). Answered with `Opened(.., PathBuf::from(name))`.
    OpenBytes { name: String, bytes: Vec<u8>, password: Option<String> },
    Close(DocId),
    Render(PageKey),
    Outline(DocId),
    Annots(DocId),
    Fields(DocId),
    TextLayer(DocId, u16),
    Search(DocId, String),
    NewBlank,
    Edit(DocId, EditOp),
    Undo(DocId),
    Redo(DocId),
    Save { id: DocId, path: PathBuf, then_close: bool },
    /// `split`: `pages` are where each part starts; else the pages to extract into the file `dir_or_path`.
    Export { id: DocId, pages: Vec<u16>, split: bool, dir_or_path: PathBuf },
    /// (file name, bytes) in order; answered with `Combined` (a new unsaved document).
    Combine(Vec<(String, Vec<u8>)>),
    /// A password-locked copy written to `out` (web: downloaded as `out`'s file name). No Debug: holds the password.
    Protect { id: DocId, password: String, allow_print: bool, allow_copy: bool, out: PathBuf },
}

/// (dirty, can_undo, can_redo) after the request.
pub type EditFlags = (bool, bool, bool);

pub enum Response {
    Opened(Result<DocInfo, CoreError>, PathBuf),
    Rendered(PageKey, Result<Arc<RenderedPage>, CoreError>),
    Outline(DocId, Result<Vec<OutlineItem>, CoreError>),
    Annots(DocId, Result<Vec<AnnotInfo>, CoreError>),
    Fields(DocId, Result<Vec<FieldInfo>, CoreError>),
    TextLayer(DocId, u16, Result<Arc<Vec<TextRun>>, CoreError>),
    Searched(DocId, String, Result<SearchResult, CoreError>),
    Blank(Result<Vec<u8>, CoreError>),
    /// Edit, undo or redo; `Ok(None)` = nothing to undo/redo.
    Edited(DocId, Result<Option<DocInfo>, CoreError>, EditFlags),
    Saved(DocId, PathBuf, Result<(), String>, bool /* then_close */, EditFlags),
    /// Number of files written; the bool is "source had a password" (the output has none).
    Exported(Result<usize, String>, bool),
    Combined(Result<DocInfo, CoreError>),
    /// The written file's name.
    Protected(Result<String, String>),
}

fn flags(store: &DocStore, id: DocId) -> EditFlags {
    (store.is_dirty(id), store.can_undo(id), store.can_redo(id))
}

#[cfg(not(target_arch = "wasm32"))]
fn save(store: &mut DocStore, id: DocId, path: &std::path::Path) -> Result<(), String> {
    if store.path_open_as_other(id, path) {
        return Err("That file is open in another tab — close it first".into());
    }
    crate::save::atomic_write(path, store.bytes(id).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    // the file is written, so the save succeeded; a failed rekey only leaves the old path key
    store.mark_saved(id);
    // Save As: the document now lives at `path` (reopening it must find this tab; split names come from it)
    if store.info(id).map_err(|e| e.to_string())?.path != path {
        if let Err(e) = store.set_path(id, path) {
            eprintln!("save: could not rekey tab to {}: {e}", path.display());
        }
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn export(store: &DocStore, id: DocId, pages: &[u16], split: bool, out: &std::path::Path) -> Result<usize, String> {
    let e = |e: CoreError| e.to_string();
    if !split {
        if store.is_path_open(out) {
            return Err("That file is open in a tab — close it first".into());
        }
        crate::save::atomic_write(out, &store.extract(id, pages).map_err(e)?).map_err(|e| e.to_string())?;
        return Ok(1);
    }
    let parts = store.split(id, pages).map_err(e)?;
    let path = &store.info(id).map_err(e)?.path;
    let stem = path.file_stem().map_or("Document".into(), |s| s.to_string_lossy());
    for (i, b) in parts.iter().enumerate() {
        crate::save::write_new(out, &format!("{stem} (part {})", i + 1), b)
            .map_err(|e| format!("wrote {i} of {}: {e}", parts.len()))?;
    }
    Ok(parts.len())
}

#[cfg(not(target_arch = "wasm32"))]
fn protect(store: &DocStore, id: DocId, password: &str, print: bool, copy: bool, out: &std::path::Path) -> Result<String, String> {
    if store.is_path_open(out) {
        return Err("That file is open in a tab — close it first".into());
    }
    let bytes = store.protect(id, Some(password), print, copy).map_err(|e| e.to_string())?;
    crate::save::atomic_write(out, &bytes).map_err(|e| e.to_string())?;
    Ok(out.file_name().map_or_else(|| out.display().to_string(), |n| n.to_string_lossy().into_owned()))
}

/// Web: downloads the copy as `out`'s file name; not added to Recent.
#[cfg(target_arch = "wasm32")]
fn protect(store: &DocStore, id: DocId, password: &str, print: bool, copy: bool, out: &std::path::Path) -> Result<String, String> {
    let name = out.file_name().map_or("Document (protected).pdf".into(), |n| n.to_string_lossy().into_owned());
    crate::web::download(&name, &store.protect(id, Some(password), print, copy).map_err(|e| e.to_string())?);
    Ok(name)
}

/// Web: Save downloads the file and replaces its Recent entry; the name is `path`'s file name.
#[cfg(target_arch = "wasm32")]
fn save(store: &mut DocStore, id: DocId, path: &std::path::Path) -> Result<(), String> {
    let name = path.file_name().map_or("Document.pdf".into(), |n| n.to_string_lossy().into_owned());
    let bytes = store.bytes(id).map_err(|e| e.to_string())?;
    crate::web::download(&name, bytes);
    crate::web::recent_put(&name, bytes, true);
    store.mark_saved(id);
    // Save As: the tab now carries the new name
    if store.info(id).map_err(|e| e.to_string())?.path != std::path::Path::new(&name) {
        store.rename(id, &name).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Web: downloads `<stem> (pages).pdf` or one `<stem> (part N).pdf` per part; `_out` is unused.
#[cfg(target_arch = "wasm32")]
fn export(store: &DocStore, id: DocId, pages: &[u16], split: bool, _out: &std::path::Path) -> Result<usize, String> {
    let e = |e: CoreError| e.to_string();
    let path = &store.info(id).map_err(e)?.path;
    if !split {
        crate::web::download(&crate::save::extract_name(path), &store.extract(id, pages).map_err(e)?);
        return Ok(1);
    }
    let parts = store.split(id, pages).map_err(e)?;
    let stem = path.file_stem().map_or("Document".into(), |s| s.to_string_lossy());
    for (i, b) in parts.iter().enumerate() {
        crate::web::download(&format!("{stem} (part {}).pdf", i + 1), b);
    }
    Ok(parts.len())
}

/// Pops the next request, dropping `Render`s that are no longer wanted. Others are never dropped.
pub fn take_next(queue: &mut VecDeque<Request>, wanted: &HashSet<PageKey>) -> Option<Request> {
    while let Some(r) = queue.pop_front() {
        match &r {
            Request::Render(k) if !wanted.contains(k) => continue,
            _ => return Some(r),
        }
    }
    None
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Shared {
    queue: Mutex<VecDeque<Request>>,
    wanted: Mutex<HashSet<PageKey>>,
    cv: Condvar,
    quit: AtomicBool,
}

#[cfg(not(target_arch = "wasm32"))]
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(not(target_arch = "wasm32"))]
pub struct Worker {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

fn handle(store: &mut DocStore, r: Request) -> Option<Response> {
    Some(match r {
        Request::Open { path, password } => Response::Opened(store.open(&path, password.as_deref()), path),
        Request::OpenBytes { name, bytes, password } => {
            Response::Opened(store.open_bytes(&name, bytes, password.as_deref()), PathBuf::from(name))
        }
        Request::Close(id) => {
            let _ = store.close(id);
            return None;
        }
        Request::Render(k) => {
            let res = store.render_page(k.doc, k.page, k.scale_q as f32 / 4.0, k.rot).map(Arc::new);
            Response::Rendered(k, res)
        }
        Request::Outline(id) => Response::Outline(id, store.outline(id)),
        Request::Annots(id) => Response::Annots(id, store.annotations(id)),
        Request::Fields(id) => Response::Fields(id, store.fields(id)),
        Request::TextLayer(id, p) => Response::TextLayer(id, p, store.text_layer(id, p).map(Arc::new)),
        Request::NewBlank => Response::Blank(pdf_core::blank_a4_pdf()),
        Request::Search(id, q) => {
            let res = store.search(id, &q);
            Response::Searched(id, q, res)
        }
        Request::Edit(id, op) => {
            let res = store.edit(id, op).map(Some);
            Response::Edited(id, res, flags(store, id))
        }
        Request::Undo(id) => Response::Edited(id, store.undo(id), flags(store, id)),
        Request::Redo(id) => Response::Edited(id, store.redo(id), flags(store, id)),
        Request::Save { id, path, then_close } => {
            let res = save(store, id, &path);
            // on success: the canonical path the store now keys the document by
            let path = match (&res, store.info(id)) {
                (Ok(()), Ok(i)) => i.path.clone(),
                _ => path,
            };
            Response::Saved(id, path, res, then_close, flags(store, id))
        }
        Request::Export { id, pages, split, dir_or_path } => {
            Response::Exported(export(store, id, &pages, split, &dir_or_path), store.has_password(id))
        }
        Request::Combine(files) => Response::Combined(store.combine("Combined.pdf", files)),
        Request::Protect { id, password, allow_print, allow_copy, out } => {
            Response::Protected(protect(store, id, &password, allow_print, allow_copy, &out))
        }
    })
}

/// The response reported if handling `r` panics (every request but Close gets one).
#[cfg(not(target_arch = "wasm32"))]
fn panicked(r: &Request) -> Option<Response> {
    let e = || CoreError::Corrupt("internal error while handling request".into());
    Some(match r {
        Request::Open { path, .. } => Response::Opened(Err(e()), path.clone()),
        Request::OpenBytes { name, .. } => Response::Opened(Err(e()), PathBuf::from(name)),
        Request::Close(_) => return None,
        Request::Render(k) => Response::Rendered(*k, Err(e())),
        Request::Outline(id) => Response::Outline(*id, Err(e())),
        Request::Annots(id) => Response::Annots(*id, Err(e())),
        Request::Fields(id) => Response::Fields(*id, Err(e())),
        Request::TextLayer(id, p) => Response::TextLayer(*id, *p, Err(e())),
        Request::Search(id, q) => Response::Searched(*id, q.clone(), Err(e())),
        Request::NewBlank => Response::Blank(Err(e())),
        Request::Edit(id, _) | Request::Undo(id) | Request::Redo(id) => Response::Edited(*id, Err(e()), (true, false, false)),
        Request::Save { id, path, then_close } => {
            Response::Saved(*id, path.clone(), Err(e().to_string()), *then_close, (true, false, false))
        }
        Request::Export { .. } => Response::Exported(Err(e().to_string()), false),
        Request::Combine(_) => Response::Combined(Err(e())),
        Request::Protect { .. } => Response::Protected(Err(e().to_string())),
    })
}

#[cfg(not(target_arch = "wasm32"))]
impl Worker {
    /// The thread owns the `DocStore`; fails if PDFium cannot be loaded from `lib_dir`.
    pub fn spawn(lib_dir: PathBuf, sink: impl Fn(Response) + Send + 'static) -> Result<Worker, CoreError> {
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        let s = shared.clone();
        let thread = std::thread::spawn(move || {
            if let Err(e) = pdf_core::init(&lib_dir) {
                let _ = tx.send(Err(e));
                return;
            }
            let _ = tx.send(Ok(()));
            let mut store = DocStore::new();
            loop {
                let req = {
                    let mut q = lock(&s.queue);
                    loop {
                        if s.quit.load(Ordering::SeqCst) {
                            return;
                        }
                        if let Some(r) = take_next(&mut q, &lock(&s.wanted)) {
                            break r;
                        }
                        q = s.cv.wait(q).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let failed = panicked(&req);
                match catch_unwind(AssertUnwindSafe(|| handle(&mut store, req))) {
                    Ok(Some(resp)) => sink(resp),
                    Ok(None) => {}
                    Err(_) => failed.into_iter().for_each(&sink),
                }
            }
        });
        match rx.recv() {
            Ok(Ok(())) => Ok(Worker { shared, thread: Some(thread) }),
            Ok(Err(e)) => Err(e),
            Err(_) => Err(CoreError::Corrupt("worker thread died during startup".into())),
        }
    }

    /// A `Render` whose key is not in the current wanted set is dropped without a response; call `set_wanted` first.
    pub fn send(&self, r: Request) {
        lock(&self.shared.queue).push_back(r);
        self.shared.cv.notify_one();
    }

    /// Replaces the wanted set; queued `Render`s outside it are dropped without a response.
    pub fn set_wanted(&self, keys: HashSet<PageKey>) {
        *lock(&self.shared.wanted) = keys;
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Worker {
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::SeqCst);
        drop(lock(&self.shared.queue)); // order the flag before the waiter's re-check
        self.shared.cv.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Web: no threads. Requests run on the UI thread, one per timer tick, so the UI stays responsive.
#[cfg(target_arch = "wasm32")]
pub struct Worker {
    shared: std::rc::Rc<WebShared>,
}

#[cfg(target_arch = "wasm32")]
struct WebShared {
    queue: std::cell::RefCell<VecDeque<Request>>,
    wanted: std::cell::RefCell<HashSet<PageKey>>,
    store: std::cell::RefCell<DocStore>,
    sink: Box<dyn Fn(Response)>,
    timer: slint::Timer,
}

#[cfg(target_arch = "wasm32")]
impl Worker {
    /// `lib_dir` is unused: the PDFium module must already be bound from JS (`initialize_pdfium_render`).
    pub fn spawn(lib_dir: PathBuf, sink: impl Fn(Response) + Send + 'static) -> Result<Worker, CoreError> {
        pdf_core::init(&lib_dir)?;
        let shared = std::rc::Rc::new(WebShared {
            queue: Default::default(),
            wanted: Default::default(),
            store: std::cell::RefCell::new(DocStore::new()),
            sink: Box::new(sink),
            timer: slint::Timer::default(),
        });
        Ok(Worker { shared })
    }

    pub fn send(&self, r: Request) {
        self.shared.queue.borrow_mut().push_back(r);
        if self.shared.timer.running() {
            return;
        }
        let weak = std::rc::Rc::downgrade(&self.shared);
        self.shared.timer.start(slint::TimerMode::Repeated, std::time::Duration::ZERO, move || {
            let Some(s) = weak.upgrade() else { return };
            let next = take_next(&mut s.queue.borrow_mut(), &s.wanted.borrow());
            let Some(req) = next else {
                s.timer.stop();
                return;
            };
            let resp = handle(&mut s.store.borrow_mut(), req);
            resp.into_iter().for_each(&s.sink);
        });
    }

    pub fn set_wanted(&self, keys: HashSet<PageKey>) {
        *self.shared.wanted.borrow_mut() = keys;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_core::Rotation;

    fn key(page: u16) -> PageKey {
        PageKey { doc: DocId(1), page, scale_q: 4, rot: Rotation::R0 }
    }

    #[test]
    fn queue_drops_requests_not_in_latest_wanted_set() {
        let mut q: VecDeque<Request> =
            [Request::Render(key(1)), Request::Render(key(2)), Request::Search(DocId(1), "a".into())].into();
        let wanted = HashSet::from([key(2)]);
        assert!(matches!(take_next(&mut q, &wanted), Some(Request::Render(k)) if k == key(2)));
        assert!(matches!(take_next(&mut q, &wanted), Some(Request::Search(..))));
        assert!(take_next(&mut q, &wanted).is_none());
    }
}
