use my_office::{
    page_cache::PageKey,
    worker::{Request, Response, Worker},
};
use pdf_core::{CoreError, DocId, Rotation};
use std::{collections::HashSet, path::PathBuf, sync::mpsc, time::Duration};

const T: Duration = Duration::from_secs(20);

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[test]
fn worker_opens_renders_and_reports_errors_via_sink() {
    let lib = std::env::var_os("PDFIUM_DIR").map(PathBuf::from).unwrap_or_else(|| root().join("vendor/pdfium").join(pdf_core::platform_dir()));
    let (tx, rx) = mpsc::channel();
    let w = Worker::spawn(lib, move |r| {
        let _ = tx.send(r);
    })
    .unwrap();
    let fx = |n: &str| root().join("crates/pdf-core/tests/fixtures").join(n);

    w.send(Request::Open { path: fx("hello-3p.pdf"), password: None });
    let Response::Opened(Ok(info), _) = rx.recv_timeout(T).unwrap() else { panic!("open failed") };
    assert_eq!(info.page_count, 3);

    let k = PageKey { doc: info.id, page: 0, scale_q: 4, rot: Rotation::R0 };
    w.set_wanted(HashSet::from([k]));
    w.send(Request::Render(k));
    let Response::Rendered(rk, Ok(p)) = rx.recv_timeout(T).unwrap() else { panic!("render failed") };
    assert_eq!(rk, k);
    assert!(p.width > 0);

    w.send(Request::Open { path: fx("corrupt.pdf"), password: None });
    assert!(matches!(rx.recv_timeout(T).unwrap(), Response::Opened(Err(CoreError::Corrupt(_)), _)));

    // a stale render (not wanted) is dropped; the search queued behind it still answers
    let stale = PageKey { doc: DocId(info.id.0), page: 1, scale_q: 4, rot: Rotation::R0 };
    w.send(Request::Render(stale));
    w.send(Request::Search(info.id, "Halo".into()));
    assert!(matches!(rx.recv_timeout(T).unwrap(), Response::Searched(..)));
}

#[test]
fn spawn_fails_when_library_missing() {
    assert!(matches!(Worker::spawn(PathBuf::from("/nonexistent-pdfium"), |_| {}), Err(CoreError::LibraryMissing(_))));
}
