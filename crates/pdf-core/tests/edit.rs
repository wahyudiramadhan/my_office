mod common;
use common::{fixture, store};
use pdf_core::{CoreError, DocId, DocStore, EditOp};

fn open(name: &str) -> (DocStore, DocId) {
    let mut s = store();
    let id = s.open(&fixture(name), None).unwrap().id;
    (s, id)
}

/// /Rotate of `page`, read from the store's current bytes.
fn rotation(s: &DocStore, id: DocId, page: u32) -> i64 {
    let d = lopdf::Document::load_mem(s.bytes(id).unwrap()).unwrap();
    let pid = d.get_pages()[&(page + 1)];
    d.get_object(pid).unwrap().as_dict().unwrap().get(b"Rotate").and_then(|o| o.as_i64()).unwrap_or(0)
}

fn text(s: &DocStore, id: DocId, page: u16) -> String {
    s.text_layer(id, page).unwrap().iter().map(|r| r.text.as_str()).collect()
}

fn rotate(pages: Vec<u16>, quarter_turns: i8) -> EditOp {
    EditOp::RotatePages { pages, quarter_turns }
}

fn hello_bytes() -> Vec<u8> {
    std::fs::read(fixture("hello-3p.pdf")).unwrap()
}

#[test]
fn rotate_then_undo_redo() {
    let (mut s, id) = open("hello-3p.pdf");
    assert!(!s.is_dirty(id) && !s.can_undo(id));
    s.edit(id, rotate(vec![0], 1)).unwrap();
    assert_eq!(rotation(&s, id, 0), 90);
    assert!(s.is_dirty(id));
    assert!(s.undo(id).unwrap().is_some());
    assert_eq!(rotation(&s, id, 0), 0);
    assert!(!s.is_dirty(id) && s.can_redo(id));
    assert!(s.redo(id).unwrap().is_some());
    assert_eq!(rotation(&s, id, 0), 90);
    assert!(s.is_dirty(id));
    assert!(s.redo(id).unwrap().is_none());
}

#[test]
fn rotate_ccw_wraps() {
    let (mut s, id) = open("hello-3p.pdf");
    s.edit(id, rotate(vec![1], -1)).unwrap();
    assert_eq!(rotation(&s, id, 1), 270);
    s.edit(id, rotate(vec![1], 2)).unwrap();
    assert_eq!(rotation(&s, id, 1), 90);
}

#[test]
fn rotate_by_zero_turns_is_rejected() {
    let (mut s, id) = open("hello-3p.pdf");
    for q in [0, 4, -4] {
        let err = s.edit(id, rotate(vec![0], q)).unwrap_err();
        assert!(matches!(err, CoreError::InvalidEdit(_)), "{err:?}");
    }
    assert!(!s.is_dirty(id) && !s.can_undo(id));
}

#[test]
fn delete_pages_updates_info() {
    let (mut s, id) = open("hello-3p.pdf");
    let before = text(&s, id, 1);
    let info = s.edit(id, EditOp::DeletePages { pages: vec![0, 2] }).unwrap();
    assert_eq!(info.page_count, 1);
    assert_eq!(info.id, id);
    assert_eq!(s.info(id).unwrap().page_count, 1);
    assert_eq!(text(&s, id, 0), before);
}

#[test]
fn delete_all_pages_is_rejected() {
    let (mut s, id) = open("hello-3p.pdf");
    let err = s.edit(id, EditOp::DeletePages { pages: vec![0, 1, 2] }).unwrap_err();
    assert!(matches!(err, CoreError::InvalidEdit(_)), "{err:?}");
    assert_eq!(s.info(id).unwrap().page_count, 3);
    assert!(!s.can_undo(id));
}

#[test]
fn invalid_pages_are_rejected() {
    let (mut s, id) = open("hello-3p.pdf");
    let err = s.edit(id, rotate(vec![], 1)).unwrap_err();
    assert!(matches!(err, CoreError::InvalidEdit(_)), "{err:?}");
    let err = s.edit(id, EditOp::DeletePages { pages: vec![3] }).unwrap_err();
    assert!(matches!(err, CoreError::PageOutOfRange { page: 3, count: 3 }), "{err:?}");
    let err = s.edit(id, EditOp::InsertFromBytes { at: 4, bytes: hello_bytes(), password: None }).unwrap_err();
    assert!(matches!(err, CoreError::PageOutOfRange { page: 4, count: 3 }), "{err:?}");
    assert!(!s.can_undo(id) && !s.is_dirty(id));
}

#[test]
fn insert_from_bytes_at_end_and_start() {
    let (mut s, id) = open("hello-3p.pdf");
    let first = text(&s, id, 0);
    let info = s.edit(id, EditOp::InsertFromBytes { at: 3, bytes: hello_bytes(), password: None }).unwrap();
    assert_eq!(info.page_count, 6);
    assert_eq!(s.undo(id).unwrap().unwrap().page_count, 3);
    let info = s.edit(id, EditOp::InsertFromBytes { at: 0, bytes: hello_bytes(), password: None }).unwrap();
    assert_eq!(info.page_count, 6);
    assert_eq!(text(&s, id, 3), first);
}

#[test]
fn insert_encrypted_needs_password() {
    let (mut s, id) = open("hello-3p.pdf");
    let enc = std::fs::read(fixture("encrypted.pdf")).unwrap();
    let err = s.edit(id, EditOp::InsertFromBytes { at: 0, bytes: enc.clone(), password: None }).unwrap_err();
    assert!(matches!(err, CoreError::PasswordRequired), "{err:?}");
    assert!(!s.can_undo(id));
    let info = s.edit(id, EditOp::InsertFromBytes { at: 0, bytes: enc, password: Some("rahasia".into()) }).unwrap();
    assert_eq!(info.page_count, 6);
}

#[test]
fn insert_corrupt_leaves_doc_unchanged() {
    let (mut s, id) = open("hello-3p.pdf");
    let bad = std::fs::read(fixture("corrupt.pdf")).unwrap();
    assert!(s.edit(id, EditOp::InsertFromBytes { at: 0, bytes: bad, password: None }).is_err());
    assert_eq!(s.info(id).unwrap().page_count, 3);
    assert!(!s.can_undo(id));
}

#[test]
fn edit_encrypted_doc_keeps_password_through_undo() {
    let mut s = store();
    let id = s.open(&fixture("encrypted.pdf"), Some("rahasia")).unwrap().id;
    s.edit(id, EditOp::DeletePages { pages: vec![0] }).unwrap();
    let err = store().open_bytes("x.pdf", s.bytes(id).unwrap().to_vec(), None).unwrap_err();
    assert!(matches!(err, CoreError::PasswordRequired), "edit dropped encryption: {err:?}");
    assert_eq!(s.undo(id).unwrap().unwrap().page_count, 3);
    assert_eq!(s.redo(id).unwrap().unwrap().page_count, 2);
    assert!(text(&s, id, 0).contains("halaman 2"));
}

#[test]
fn new_edit_clears_redo() {
    let (mut s, id) = open("hello-3p.pdf");
    s.edit(id, rotate(vec![0], 1)).unwrap();
    s.undo(id).unwrap();
    assert!(s.can_redo(id));
    s.edit(id, rotate(vec![2], 1)).unwrap();
    assert!(!s.can_redo(id));
}

#[test]
fn history_cap_20() {
    let (mut s, id) = open("hello-3p.pdf");
    for _ in 0..25 {
        s.edit(id, rotate(vec![0], 1)).unwrap();
    }
    let mut n = 0;
    while s.undo(id).unwrap().is_some() {
        n += 1;
    }
    assert_eq!(n, 20);
    assert!(s.is_dirty(id), "the opened state was trimmed away; still not the saved one");
}

#[test]
fn mark_saved_clears_dirty() {
    let (mut s, id) = open("hello-3p.pdf");
    s.edit(id, rotate(vec![0], 1)).unwrap();
    s.mark_saved(id);
    assert!(!s.is_dirty(id));
    s.undo(id).unwrap();
    assert!(s.is_dirty(id));
    s.redo(id).unwrap();
    assert!(!s.is_dirty(id));
}

#[test]
fn extract_and_split() {
    let (s, id) = open("hello-3p.pdf");
    let mut s2 = store();
    let out = s.extract(id, &[2, 0]).unwrap();
    let e = s2.open_bytes("x.pdf", out, None).unwrap();
    assert_eq!(e.page_count, 2);
    assert!(text(&s2, e.id, 0).contains("halaman 1"));
    assert!(text(&s2, e.id, 1).contains("halaman 3"));

    let parts = s.split(id, &[1]).unwrap();
    assert_eq!(parts.len(), 2);
    let counts: Vec<u16> = parts
        .into_iter()
        .enumerate()
        .map(|(i, b)| s2.open_bytes(&format!("p{i}.pdf"), b, None).unwrap().page_count)
        .collect();
    assert_eq!(counts, [1, 2]);
    assert!(matches!(s.extract(id, &[]), Err(CoreError::InvalidEdit(_))));
    assert!(matches!(s.split(id, &[3]), Err(CoreError::PageOutOfRange { .. })));
}

#[test]
fn set_path_rekeys_after_save_as() {
    let dir = std::env::temp_dir().join(format!("set-path-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (old, new, other) = (dir.join("old.pdf"), dir.join("new.pdf"), dir.join("other.pdf"));
    for p in [&old, &new, &other] {
        std::fs::write(p, hello_bytes()).unwrap();
    }
    let mut s = store();
    let id = s.open(&old, None).unwrap().id;
    let other_id = s.open(&other, None).unwrap().id;
    assert!(s.path_open_as_other(id, &other));
    assert!(!s.path_open_as_other(id, &old), "its own path");
    assert!(!s.path_open_as_other(id, &new), "exists but not open");
    assert!(!s.path_open_as_other(id, &dir.join("missing.pdf")));
    assert!(s.is_path_open(&old) && s.is_path_open(&other));
    assert!(!s.is_path_open(&new) && !s.is_path_open(&dir.join("missing.pdf")));
    assert!(s.set_path(id, &other).is_err(), "already open as another doc");
    assert_eq!(s.open(&old, None).unwrap().id, id, "a failed set_path changes nothing");
    s.set_path(id, &new).unwrap();
    assert_eq!(s.info(id).unwrap().path, std::fs::canonicalize(&new).unwrap());
    assert_eq!(s.open(&new, None).unwrap().id, id);
    let reopened = s.open(&old, None).unwrap().id;
    assert!(reopened != id && reopened != other_id);
    drop(s);
    std::fs::remove_dir_all(&dir).unwrap();
}
