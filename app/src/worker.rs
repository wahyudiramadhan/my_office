use crate::page_cache::PageKey;
use pdf_core::{CoreError, DocId, DocInfo, DocStore, OutlineItem, RenderedPage, SearchResult, TextRun};
use std::{
    collections::{HashSet, VecDeque},
    panic::{catch_unwind, AssertUnwindSafe},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Condvar, Mutex, MutexGuard,
    },
    thread::JoinHandle,
};

pub enum Request {
    Open { path: PathBuf, password: Option<String> },
    Close(DocId),
    Render(PageKey),
    Outline(DocId),
    TextLayer(DocId, u16),
    Search(DocId, String),
}

pub enum Response {
    Opened(Result<DocInfo, CoreError>, PathBuf),
    Rendered(PageKey, Result<Arc<RenderedPage>, CoreError>),
    Outline(DocId, Result<Vec<OutlineItem>, CoreError>),
    TextLayer(DocId, u16, Result<Arc<Vec<TextRun>>, CoreError>),
    Searched(DocId, String, Result<SearchResult, CoreError>),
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

#[derive(Default)]
struct Shared {
    queue: Mutex<VecDeque<Request>>,
    wanted: Mutex<HashSet<PageKey>>,
    cv: Condvar,
    quit: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Worker {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

fn handle(store: &mut DocStore, r: Request) -> Option<Response> {
    Some(match r {
        Request::Open { path, password } => Response::Opened(store.open(&path, password.as_deref()), path),
        Request::Close(id) => {
            let _ = store.close(id);
            return None;
        }
        Request::Render(k) => {
            let res = store.render_page(k.doc, k.page, k.scale_q as f32 / 4.0, k.rot).map(Arc::new);
            Response::Rendered(k, res)
        }
        Request::Outline(id) => Response::Outline(id, store.outline(id)),
        Request::TextLayer(id, p) => Response::TextLayer(id, p, store.text_layer(id, p).map(Arc::new)),
        Request::Search(id, q) => {
            let res = store.search(id, &q);
            Response::Searched(id, q, res)
        }
    })
}

/// The response reported if handling `r` panics (every request but Close gets one).
fn panicked(r: &Request) -> Option<Response> {
    let e = || CoreError::Corrupt("internal error while handling request".into());
    Some(match r {
        Request::Open { path, .. } => Response::Opened(Err(e()), path.clone()),
        Request::Close(_) => return None,
        Request::Render(k) => Response::Rendered(*k, Err(e())),
        Request::Outline(id) => Response::Outline(*id, Err(e())),
        Request::TextLayer(id, p) => Response::TextLayer(*id, *p, Err(e())),
        Request::Search(id, q) => Response::Searched(*id, q.clone(), Err(e())),
    })
}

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
