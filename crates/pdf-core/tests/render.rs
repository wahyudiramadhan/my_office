mod common;
use common::{fixture, store, write_text_pdf};
use pdf_core::{CoreError, Rotation, MAX_RENDER_SIDE_PX, MIN_SCALE};

fn near(a: u32, b: u32, tol: u32) -> bool {
    a.abs_diff(b) <= tol
}

fn open_hello() -> (pdf_core::DocStore, pdf_core::DocId) {
    let mut s = store();
    let id = s.open(&fixture("hello-3p.pdf"), None).unwrap().id;
    (s, id)
}

#[test]
fn render_size_follows_points_times_scale() {
    let (s, id) = open_hello();
    let r = s.render_page(id, 0, 1.0, Rotation::R0).unwrap();
    assert!(near(r.width, 595, 1) && near(r.height, 842, 1));
    assert_eq!(r.rgba.len(), (r.width * r.height * 4) as usize);
    let r = s.render_page(id, 0, 2.0, Rotation::R0).unwrap();
    assert!(near(r.width, 1190, 2) && near(r.height, 1684, 2));
    assert_eq!(r.rgba.len(), (r.width * r.height * 4) as usize);
}

#[test]
fn render_rotation_90_swaps_dimensions() {
    let (s, id) = open_hello();
    let r = s.render_page(id, 0, 1.0, Rotation::R90).unwrap();
    assert!(near(r.width, 842, 1) && near(r.height, 595, 1));
}

#[test]
fn render_mixed_page_uses_its_own_size() {
    let (s, id) = open_hello();
    let r = s.render_page(id, 1, 1.0, Rotation::R0).unwrap();
    assert!(near(r.width, 842, 1) && near(r.height, 595, 1));
}

#[test]
fn render_out_of_range_page_errors() {
    let (s, id) = open_hello();
    assert!(matches!(
        s.render_page(id, 3, 1.0, Rotation::R0),
        Err(CoreError::PageOutOfRange { page: 3, count: 3 })
    ));
}

#[test]
fn render_clamps_longest_side_to_8192() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("banner.pdf");
    write_text_pdf(&p, &[(14400.0, 200.0, "banner")]);
    let mut s = store();
    let id = s.open(&p, None).unwrap().id;
    let r = s.render_page(id, 0, 8.0, Rotation::R0).unwrap();
    assert_eq!(r.width.max(r.height), MAX_RENDER_SIDE_PX);
    let expect_h = (200.0 * MAX_RENDER_SIDE_PX as f32 / 14400.0).round() as u32;
    assert!(near(r.height, expect_h, 1));
    assert_eq!(r.rgba.len(), (r.width * r.height * 4) as usize);
}

#[test]
fn render_clamps_tiny_scale() {
    let (s, id) = open_hello();
    let a = s.render_page(id, 0, 0.0, Rotation::R0).unwrap();
    let b = s.render_page(id, 0, MIN_SCALE, Rotation::R0).unwrap();
    assert_eq!((a.width, a.height), (b.width, b.height));
    assert!(a.width >= 1 && a.height >= 1);
}

#[test]
fn render_text_page_is_not_blank() {
    let (s, id) = open_hello();
    let r = s.render_page(id, 0, 1.0, Rotation::R0).unwrap();
    assert!(r.rgba.chunks_exact(4).any(|p| p[0] < 128));
    assert!(r.rgba.chunks_exact(4).all(|p| p[3] == 255));
}

#[test]
fn render_after_source_deleted_still_works() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("tmp.pdf");
    std::fs::copy(fixture("hello-3p.pdf"), &p).unwrap();
    let mut s = store();
    let id = s.open(&p, None).unwrap().id;
    std::fs::remove_file(&p).unwrap();
    assert!(s.render_page(id, 0, 1.0, Rotation::R0).is_ok());
}
