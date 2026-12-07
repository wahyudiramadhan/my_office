mod common;
use common::{fixture, store};

fn open(name: &str) -> (pdf_core::DocStore, pdf_core::DocId) {
    let mut s = store();
    let id = s.open(&fixture(name), None).unwrap().id;
    (s, id)
}

#[test]
fn outline_returns_nested_items_with_targets() {
    let (s, id) = open("outline.pdf");
    let o = s.outline(id).unwrap();
    assert_eq!(o.len(), 2);
    assert_eq!((o[0].title.as_str(), o[0].page), ("Bab 1", Some(0)));
    assert_eq!((o[1].title.as_str(), o[1].page), ("Bab 2", Some(1)));
    assert_eq!(o[1].children.len(), 1);
    assert_eq!((o[1].children[0].title.as_str(), o[1].children[0].page), ("Bab 2.1", Some(2)));
    let (s, id) = open("hello-3p.pdf");
    assert!(s.outline(id).unwrap().is_empty());
}

#[test]
fn text_layer_joins_to_page_text_in_top_left_coords() {
    let (s, id) = open("hello-3p.pdf");
    let runs = s.text_layer(id, 0).unwrap();
    let joined: String = runs.iter().map(|r| r.text.as_str()).collect();
    assert!(joined.contains("Halo Dunia halaman 1"), "{joined:?}");
    let r = runs[0].rect;
    assert!((50.0..=90.0).contains(&r.y), "y={}", r.y);
    assert!((r.x - 72.0).abs() <= 2.0, "x={}", r.x);
}

#[test]
fn search_is_case_insensitive_and_hits_every_page() {
    let (s, id) = open("hello-3p.pdf");
    let r = s.search(id, "HALAMAN").unwrap();
    assert!(!r.truncated);
    assert_eq!(r.hits.iter().map(|h| h.page).collect::<Vec<_>>(), vec![0, 1, 2]);
    assert!(r.hits.iter().all(|h| !h.rects.is_empty()));
}

#[test]
fn search_without_match_or_blank_query_is_empty() {
    let (s, id) = open("hello-3p.pdf");
    for q in ["tidakada", "", "   "] {
        let r = s.search(id, q).unwrap();
        assert!(r.hits.is_empty() && !r.truncated, "{q:?}");
    }
}

#[test]
fn image_only_page_has_empty_text_layer_and_no_hits() {
    let (s, id) = open("scan-1p.pdf");
    assert!(s.text_layer(id, 0).unwrap().is_empty());
    assert!(s.search(id, "halaman").unwrap().hits.is_empty());
}
