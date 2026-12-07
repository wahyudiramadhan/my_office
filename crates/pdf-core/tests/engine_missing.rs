// Own test binary: init is process-global, so this must run before any successful init.
use pdf_core::CoreError;

#[test]
fn init_with_empty_dir_is_library_missing() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(pdf_core::init(dir.path()), Err(CoreError::LibraryMissing(_))));
}
