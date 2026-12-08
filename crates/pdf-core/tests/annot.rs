mod common;
use common::{fixture, store};
use pdf_core::{SignatureArt, AnnotInfo, AnnotKind, CoreError, DocId, DocStore, EditOp, MarkupStyle, NewAnnot, RectPt, Rotation};

const WHEN: i64 = 1_796_634_000_000; // 2026-12-07 09:00 UTC
const RED: [u8; 3] = [255, 0, 0];

fn open(name: &str) -> (DocStore, DocId) {
    let mut s = store();
    let id = s.open(&fixture(name), None).unwrap().id;
    (s, id)
}

fn add(s: &mut DocStore, id: DocId, page: u16, annot: NewAnnot) -> Result<(), CoreError> {
    s.edit(id, EditOp::AddAnnot { page, annot, author: "Uji".into(), when_ms: WHEN }).map(|_| ())
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> RectPt {
    RectPt { x, y, w, h }
}

fn near(a: RectPt, b: RectPt) -> bool {
    [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)].iter().all(|(p, q)| (p - q).abs() <= 1.0)
}

/// `a` lies on `run`'s line: horizontally inside it, vertical centre inside it. Markup uses loose char boxes
/// (font ascent/descent), which are taller and start at the glyph origin, unlike the run's tight box.
fn on_line(a: RectPt, run: RectPt) -> bool {
    let cy = a.y + a.h / 2.0;
    a.x >= run.x - 2.0 && a.x + a.w <= run.x + run.w + 1.0 && cy > run.y && cy < run.y + run.h && a.h < 2.0 * run.h
}

/// Every /Annots entry of `page` has a non-empty /AP /N stream.
fn has_ap(bytes: &[u8], page: u32) -> bool {
    let doc = lopdf::Document::load_mem(bytes).unwrap();
    let p = doc.get_dictionary(doc.get_pages()[&(page + 1)]).unwrap();
    let Ok(annots) = p.get(b"Annots").and_then(|o| doc.dereference(o).map(|(_, o)| o)).and_then(|o| o.as_array()) else {
        return true;
    };
    annots.iter().all(|a| {
        let d = doc.dereference(a).unwrap().1.as_dict().unwrap();
        d.get(b"AP")
            .ok()
            .and_then(|o| doc.dereference(o).ok())
            .and_then(|(_, o)| o.as_dict().ok())
            .and_then(|ap| ap.get(b"N").ok())
            .and_then(|n| doc.dereference(n).ok())
            .and_then(|(_, o)| o.as_stream().ok())
            .is_some_and(|s| !s.decompressed_content().unwrap_or_else(|_| s.content.clone()).is_empty())
    })
}

/// /C of the first FreeText on page 0, read with lopdf.
fn free_text_c(bytes: &[u8]) -> Option<Vec<f32>> {
    let doc = lopdf::Document::load_mem(bytes).unwrap();
    let p = doc.get_dictionary(doc.get_pages()[&1]).unwrap();
    let annots = doc.dereference(p.get(b"Annots").ok()?).ok()?.1.as_array().ok()?;
    annots.iter().find_map(|a| {
        let d = doc.dereference(a).ok()?.1.as_dict().ok()?;
        (d.get(b"Subtype").ok()?.as_name().ok()? == b"FreeText").then_some(())?;
        d.get(b"C").ok()?.as_array().ok()?.iter().map(|v| v.as_float().ok()).collect()
    })
}

/// A non-white pixel inside `r` at scale 1.
fn inked(s: &DocStore, id: DocId, page: u16, r: RectPt) -> bool {
    let img = s.render_page(id, page, 1.0, Rotation::R0).unwrap();
    let (x0, y0) = (r.x.max(0.0) as u32, r.y.max(0.0) as u32);
    let (x1, y1) = (((r.x + r.w) as u32).min(img.width), ((r.y + r.h) as u32).min(img.height));
    (y0..y1).any(|y| (x0..x1).any(|x| img.rgba[((y * img.width + x) * 4) as usize..][..3] != [255, 255, 255]))
}

#[test]
fn each_kind_roundtrips_with_ap() {
    let markup = |style| (NewAnnot::Markup { style, from: (72.0, 70.0), to: (200.0, 70.0), color: [255, 255, 0] }, None, "");
    let cases: Vec<(NewAnnot, Option<RectPt>, &str)> = vec![
        (NewAnnot::Note { at: (300.0, 300.0), text: "Catatan".into(), color: RED }, Some(rect(300.0, 300.0, 20.0, 20.0)), "Catatan"),
        markup(MarkupStyle::Highlight),
        markup(MarkupStyle::Underline),
        markup(MarkupStyle::StrikeOut),
        (
            NewAnnot::Ink { points: vec![(100.0, 400.0), (150.0, 420.0), (200.0, 410.0)], color: RED },
            Some(rect(98.0, 398.0, 104.0, 24.0)),
            "",
        ),
        (NewAnnot::Square { rect: rect(100.0, 500.0, 100.0, 50.0), color: RED }, Some(rect(100.0, 500.0, 100.0, 50.0)), ""),
        (
            NewAnnot::FreeText { rect: rect(100.0, 600.0, 150.0, 40.0), text: "Kotak".into(), color: RED },
            Some(rect(100.0, 600.0, 150.0, 40.0)),
            "Kotak",
        ),
        (
            NewAnnot::Stamp { at: (400.0, 200.0), label: "DISETUJUI".into(), color: RED },
            Some(rect(325.0, 180.0, 150.0, 40.0)),
            "DISETUJUI",
        ),
    ];
    let kinds = [
        AnnotKind::Note,
        AnnotKind::Highlight,
        AnnotKind::Underline,
        AnnotKind::StrikeOut,
        AnnotKind::Ink,
        AnnotKind::Square,
        AnnotKind::FreeText,
        AnnotKind::Stamp,
    ];
    for ((annot, want, contents), kind) in cases.into_iter().zip(kinds) {
        let (mut s, id) = open("hello-3p.pdf");
        add(&mut s, id, 0, annot).unwrap();
        let list = s.annotations(id).unwrap();
        assert_eq!(list.len(), 1, "{kind:?}: {list:?}");
        let a = &list[0];
        assert_eq!((a.kind, a.page, a.index), (kind, 0, 0));
        match want {
            Some(w) => assert!(near(a.rect, w), "{kind:?}: {:?} vs {w:?}", a.rect),
            None => assert!(on_line(a.rect, s.text_layer(id, 0).unwrap()[0].rect), "{kind:?}: {:?}", a.rect),
        }
        assert_eq!((a.contents.as_str(), a.author.as_str()), (contents, "Uji"), "{kind:?}");
        assert!(a.date.starts_with("D:2026"), "{kind:?}: {}", a.date);
        let want_color = if matches!(kind, AnnotKind::Highlight | AnnotKind::Underline | AnnotKind::StrikeOut) { [255, 255, 0] } else { RED };
        assert_eq!(a.color, Some(want_color), "{kind:?}");
        assert!(has_ap(s.bytes(id).unwrap(), 0), "{kind:?}: no AP");
        assert!(inked(&s, id, 0, a.rect), "{kind:?}: not drawn");
    }
}

#[test]
fn markup_rects_follow_text() {
    let (s, id) = open("hello-3p.pdf");
    let run = s.text_layer(id, 0).unwrap()[0].rect;
    let r = s.markup_rects(id, 0, (72.0, 70.0), (200.0, 70.0)).unwrap();
    assert_eq!(r.len(), 1, "{r:?}");
    assert!((r[0].x - 72.0).abs() <= 1.0 && r[0].w > 100.0 && r[0].w < 140.0, "{r:?}");
    assert!(on_line(r[0], run), "{r:?} vs {run:?}");
    assert!(s.markup_rects(id, 0, (300.0, 500.0), (300.0, 500.0)).unwrap().is_empty());
}

#[test]
fn markup_rects_split_per_line() {
    let (s, id) = open("two-lines.pdf");
    let runs = s.text_layer(id, 0).unwrap();
    let r = s.markup_rects(id, 0, (150.0, 73.0), (150.0, 101.0)).unwrap();
    assert_eq!(r.len(), 2, "{r:?}");
    assert!(r[0].y < r[1].y && (r[1].x - 72.0).abs() <= 1.0 && r[0].x > 140.0, "{r:?}");
    let centre = |r: RectPt| r.y + r.h / 2.0;
    assert!((centre(r[0]) - centre(runs[0].rect)).abs() < 6.0 && (centre(r[1]) - centre(runs.last().unwrap().rect)).abs() < 6.0, "{r:?} vs runs");
}

#[test]
fn markup_without_text_is_rejected() {
    let (mut s, id) = open("hello-3p.pdf");
    let annot = NewAnnot::Markup { style: MarkupStyle::Highlight, from: (300.0, 500.0), to: (310.0, 510.0), color: RED };
    assert!(matches!(add(&mut s, id, 0, annot), Err(CoreError::InvalidEdit(_))));
    assert!(!s.can_undo(id));
}

#[test]
fn square_roundtrip_on_offset_box_and_rotated_page() {
    let want = rect(50.0, 60.0, 100.0, 40.0);
    let (mut s, id) = open("offset-box.pdf");
    add(&mut s, id, 0, NewAnnot::Square { rect: want, color: RED }).unwrap();
    let got = s.annotations(id).unwrap()[0].rect;
    assert!(near(got, want), "offset: {got:?}");

    let (mut s, id) = open("hello-3p.pdf");
    s.edit(id, EditOp::RotatePages { pages: vec![0], quarter_turns: 1 }).unwrap();
    add(&mut s, id, 0, NewAnnot::Square { rect: want, color: RED }).unwrap();
    let got = s.annotations(id).unwrap()[0].rect;
    assert!(near(got, want), "rotated: {got:?}");
}

#[test]
fn set_text_updates_note_and_free_text() {
    let (mut s, id) = open("hello-3p.pdf");
    add(&mut s, id, 0, NewAnnot::Note { at: (300.0, 300.0), text: "a".into(), color: RED }).unwrap();
    add(&mut s, id, 0, NewAnnot::FreeText { rect: rect(100.0, 600.0, 150.0, 40.0), text: "b".into(), color: RED }).unwrap();
    let before = s.annotations(id).unwrap();
    s.edit(id, EditOp::SetAnnotText { page: 0, index: 0, text: "Baru".into() }).unwrap();
    s.edit(id, EditOp::SetAnnotText { page: 0, index: 1, text: "Baru juga".into() }).unwrap();
    let after = s.annotations(id).unwrap();
    assert_eq!(after.iter().map(|a| a.contents.as_str()).collect::<Vec<_>>(), ["Baru", "Baru juga"]);
    let free = (&before[1], &after[1]);
    assert_eq!((free.1.kind, &free.1.author, &free.1.date), (AnnotKind::FreeText, &free.0.author, &free.0.date));
    assert!(near(free.1.rect, free.0.rect), "{:?}", free.1.rect);
    assert!(has_ap(s.bytes(id).unwrap(), 0));
    assert_eq!(free.1.color, Some(RED));
    assert_eq!(free_text_c(s.bytes(id).unwrap()), Some(vec![1.0, 0.0, 0.0]), "/C kept in the file");

    let hl = NewAnnot::Markup { style: MarkupStyle::Highlight, from: (72.0, 70.0), to: (200.0, 70.0), color: RED };
    add(&mut s, id, 0, hl).unwrap();
    let err = s.edit(id, EditOp::SetAnnotText { page: 0, index: 2, text: "x".into() }).unwrap_err();
    assert!(matches!(err, CoreError::InvalidEdit(_)), "{err:?}");
}

#[test]
fn delete_then_undo_restores() {
    let (mut s, id) = open("hello-3p.pdf");
    add(&mut s, id, 0, NewAnnot::Note { at: (300.0, 300.0), text: "hapus".into(), color: RED }).unwrap();
    let before: Vec<AnnotInfo> = s.annotations(id).unwrap();
    s.edit(id, EditOp::DeleteAnnot { page: 0, index: 0 }).unwrap();
    assert!(s.annotations(id).unwrap().is_empty());
    for (page, index) in [(0, 0), (9, 0)] {
        let err = s.edit(id, EditOp::DeleteAnnot { page, index }).unwrap_err();
        assert!(matches!(err, CoreError::InvalidEdit(_)), "{err:?}");
    }
    s.undo(id).unwrap();
    assert_eq!(s.annotations(id).unwrap(), before);
}

#[test]
fn existing_annotations_are_listed_and_links_skipped() {
    let (s, id) = open("annotated.pdf");
    let list = s.annotations(id).unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    let a = &list[0];
    assert_eq!((a.kind, a.index), (AnnotKind::Note, 0));
    assert_eq!((a.contents.as_str(), a.author.as_str(), a.date.as_str()), ("Lama", "Andi", "D:20250101120000"));
}

#[test]
fn rename_keeps_doc_and_changes_path() {
    let (mut s, id) = open("hello-3p.pdf");
    s.rename(id, "baru.pdf").unwrap();
    let info = s.info(id).unwrap();
    assert_eq!((info.path.to_str(), info.page_count), (Some("baru.pdf"), 3));
}

#[test]
fn signature_strokes_and_typed_round_trip() {
    let (mut s, id) = open("hello-3p.pdf");
    let (r1, r2) = (rect(100.0, 300.0, 160.0, 60.0), rect(300.0, 300.0, 160.0, 40.0));
    let strokes = SignatureArt::Strokes(vec![vec![(0.0, 0.8), (0.5, 0.1), (1.0, 0.7)], vec![(0.1, 0.9), (0.9, 0.9)]]);
    add(&mut s, id, 0, NewAnnot::Signature { rect: r1, art: strokes }).unwrap();
    add(&mut s, id, 0, NewAnnot::Signature { rect: r2, art: SignatureArt::Typed("Budi Santoso".into()) }).unwrap();
    let list = s.annotations(id).unwrap();
    assert_eq!(list.len(), 2, "{list:?}");
    for (a, r) in list.iter().zip([r1, r2]) {
        assert_eq!(a.kind, AnnotKind::Signature);
        assert!(near(a.rect, r), "{:?} vs {r:?}", a.rect);
        assert!(inked(&s, id, 0, a.rect), "{a:?}: not drawn");
    }
    assert!(has_ap(s.bytes(id).unwrap(), 0));
    let mut t = store();
    let id2 = t.open_bytes("s.pdf", s.bytes(id).unwrap().to_vec(), None).unwrap().id;
    let list = t.annotations(id2).unwrap();
    assert_eq!(list.iter().filter(|a| a.kind == AnnotKind::Signature).count(), 2);
    assert!(list.iter().all(|a| inked(&t, id2, 0, a.rect)));
}

#[test]
fn rejects_empty_signature() {
    let (mut s, id) = open("hello-3p.pdf");
    let r = rect(100.0, 300.0, 160.0, 60.0);
    for art in [SignatureArt::Strokes(vec![]), SignatureArt::Typed("  ".into())] {
        let e = add(&mut s, id, 0, NewAnnot::Signature { rect: r, art }).unwrap_err();
        assert!(matches!(e, CoreError::InvalidEdit(_)), "{e:?}");
    }
}

/// Non-white pixel bbox (w, h) and whether the dark ones are bluish, inside `r` of the 1x render.
fn ink(s: &DocStore, id: DocId, r: RectPt) -> (u32, u32, bool) {
    let img = s.render_page(id, 0, 1.0, Rotation::R0).unwrap();
    let (mut x0, mut y0, mut x1, mut y1, mut blue, mut dark) = (u32::MAX, u32::MAX, 0, 0, 0, 0);
    for y in (r.y.max(0.0) as u32)..(((r.y + r.h) as u32).min(img.height)) {
        for x in (r.x.max(0.0) as u32)..(((r.x + r.w) as u32).min(img.width)) {
            let p = &img.rgba[((y * img.width + x) * 4) as usize..][..3];
            if p == [255, 255, 255] {
                continue;
            }
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            if p[0] < 140 && p[1] < 140 {
                dark += 1;
                blue += (p[2] as i32 - p[0] as i32 > 40 && p[2] as i32 - p[1] as i32 > 20) as u32;
            }
        }
    }
    (x1.saturating_sub(x0), y1.saturating_sub(y0), dark > 0 && blue * 10 >= dark * 9)
}

#[test]
fn signatures_are_blue_and_upright_on_rotated_page() {
    for (name, turn) in [("hello-3p.pdf", false), ("hello-3p.pdf", true), ("rotated-90.pdf", false)] {
        let (mut s, id) = open(name);
        if turn {
            s.edit(id, EditOp::RotatePages { pages: vec![0], quarter_turns: 1 }).unwrap();
        }
        let (r1, r2) = (rect(60.0, 300.0, 160.0, 50.0), rect(60.0, 400.0, 160.0, 50.0));
        let st = SignatureArt::Strokes(vec![vec![(0.0, 0.5), (1.0, 0.5)], vec![(0.0, 0.9), (1.0, 0.9)]]);
        add(&mut s, id, 0, NewAnnot::Signature { rect: r1, art: st }).unwrap();
        add(&mut s, id, 0, NewAnnot::Signature { rect: r2, art: SignatureArt::Typed("Budi Santoso".into()) }).unwrap();
        let mut t = store();
        let id2 = t.open_bytes("s.pdf", s.bytes(id).unwrap().to_vec(), None).unwrap().id;
        let list = t.annotations(id2).unwrap();
        for (a, r) in list.iter().filter(|a| a.kind == AnnotKind::Signature).zip([r1, r2]) {
            assert!(near(a.rect, r), "{name}: {:?} vs {r:?}", a.rect);
            let (w, h, bluish) = ink(&t, id2, a.rect);
            assert!(w > 0 && bluish, "{name} turned={turn}: {r:?} {:?} {w}x{h} bluish={bluish}", a.rect);
            if r == r2 {
                assert!(w > 2 * h, "{name}: typed ink not horizontal: {w}x{h}");
            }
        }
    }
}
