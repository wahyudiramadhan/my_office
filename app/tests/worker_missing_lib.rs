// Must stay alone in its own file: cargo runs each test file as a separate process, and
// `pdf_core::init` succeeds immediately once PDFium is bound anywhere in the process.
use my_office::worker::Worker;
use pdf_core::CoreError;
use std::path::PathBuf;

#[test]
fn spawn_fails_when_library_missing() {
    assert!(matches!(Worker::spawn(PathBuf::from("/nonexistent-pdfium"), |_| {}), Err(CoreError::LibraryMissing(_))));
}
