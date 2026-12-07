mod common;
use common::{store, write_text_pdf};
use pdf_core::{Rotation, MAX_SEARCH_HITS};
use std::time::Instant;

#[test]
#[ignore]
fn big_document_meets_budgets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.pdf");
    let texts: Vec<String> = (1..=600).map(|n| format!("halaman {n} halaman")).collect();
    let pages: Vec<(f32, f32, &str)> = texts.iter().map(|t| (595.0, 842.0, t.as_str())).collect();
    write_text_pdf(&path, &pages);

    let mut s = store();
    let t = Instant::now();
    let id = s.open(&path, None).unwrap().id;
    let open_ms = t.elapsed().as_millis();
    let t = Instant::now();
    s.render_page(id, 0, 2.0, Rotation::R0).unwrap();
    let render_ms = t.elapsed().as_millis();
    let t = Instant::now();
    let r = s.search(id, "halaman").unwrap();
    let search_ms = t.elapsed().as_millis();
    println!("open={open_ms}ms render={render_ms}ms search={search_ms}ms");
    assert!(open_ms < 1000, "open {open_ms}ms");
    assert!(render_ms < 500, "render {render_ms}ms");
    assert!(r.hits.len() == MAX_SEARCH_HITS && r.truncated);
}
