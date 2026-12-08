mod common;
use common::{fixture, store};
use pdf_core::{CoreError, DocId, DocStore};
use std::path::Path;

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(fixture(name)).unwrap()
}

fn files(names: &[&str]) -> Vec<(String, Vec<u8>)> {
    names.iter().map(|n| (n.to_string(), bytes(n))).collect()
}

fn text(s: &DocStore, id: DocId, page: u16) -> String {
    s.text_layer(id, page).unwrap().iter().map(|r| r.text.as_str()).collect()
}

fn invalid(r: Result<pdf_core::DocInfo, CoreError>) -> String {
    match r {
        Err(CoreError::InvalidEdit(m)) => m,
        other => panic!("expected InvalidEdit, got {other:?}"),
    }
}

#[test]
fn combine_keeps_order_and_page_count() {
    let mut s = store();
    let hello = s.open(&fixture("hello-3p.pdf"), None).unwrap();
    let two = s.open(&fixture("two-lines.pdf"), None).unwrap();
    let info = s.combine("Combined.pdf", files(&["hello-3p.pdf", "two-lines.pdf", "hello-3p.pdf"])).unwrap();
    assert_eq!(info.page_count, 3 + two.page_count + 3);
    assert_eq!(info.path, Path::new("Combined.pdf"));
    for p in 0..3 {
        assert_eq!(text(&s, info.id, p), text(&s, hello.id, p));
    }
    assert_eq!(text(&s, info.id, 3), text(&s, two.id, 0));
    assert_eq!(text(&s, info.id, info.page_count - 1), text(&s, hello.id, 2));
}

#[test]
fn combined_is_new_unsaved_and_has_no_undo() {
    let mut s = store();
    let info = s.combine("Combined.pdf", files(&["hello-3p.pdf", "two-lines.pdf"])).unwrap();
    assert!(s.is_dirty(info.id));
    assert!(!s.can_undo(info.id));
    let d = lopdf::Document::load_mem(s.bytes(info.id).unwrap()).unwrap();
    assert_eq!(d.get_pages().len(), info.page_count as usize);
    s.mark_saved(info.id);
    assert!(!s.is_dirty(info.id));
}

#[test]
fn combining_twice_gives_two_documents() {
    let mut s = store();
    let a = s.combine("Combined.pdf", files(&["hello-3p.pdf", "two-lines.pdf"])).unwrap();
    let b = s.combine("Combined.pdf", files(&["hello-3p.pdf", "two-lines.pdf"])).unwrap();
    assert_ne!(a.id, b.id);
}

#[test]
fn needs_at_least_two_files() {
    let mut s = store();
    assert_eq!(invalid(s.combine("C.pdf", vec![])), "pick at least two files");
    assert_eq!(invalid(s.combine("C.pdf", files(&["hello-3p.pdf"]))), "pick at least two files");
}

#[test]
fn encrypted_file_is_rejected_by_name() {
    let mut s = store();
    let m = invalid(s.combine("C.pdf", files(&["hello-3p.pdf", "encrypted.pdf"])));
    assert!(m.contains("encrypted.pdf") && m.contains("password-protected"), "{m}");
}

#[test]
fn corrupt_file_is_rejected_by_name() {
    let mut s = store();
    let list = vec![("hello-3p.pdf".to_string(), bytes("hello-3p.pdf")), ("broken.pdf".to_string(), bytes("corrupt.pdf"))];
    let m = invalid(s.combine("C.pdf", list));
    assert!(m.contains("broken.pdf"), "{m}");
}
