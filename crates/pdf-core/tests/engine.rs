mod common;
use pdf_core::CoreError;

#[test]
fn init_with_empty_dir_is_library_missing() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(pdf_core::init(dir.path()), Err(CoreError::LibraryMissing(_))));
}

#[test]
fn init_is_idempotent_with_real_library() {
    pdf_core::init(&common::lib_dir()).unwrap();
    pdf_core::init(&common::lib_dir()).unwrap();
}
