mod common;
use common::{fixture, store};
use pdf_core::{
    CoreError, DocId, DocStore, EditOp, FieldInfo, FieldKind, FieldValue, RectPt, Rotation,
};

fn open(name: &str, pw: Option<&str>) -> (DocStore, DocId) {
    let mut s = store();
    let id = s.open(&fixture(name), pw).unwrap().id;
    (s, id)
}

/// The `nth` widget of field `name`.
fn field(s: &DocStore, id: DocId, name: &str, nth: usize) -> FieldInfo {
    s.fields(id)
        .unwrap()
        .into_iter()
        .filter(|f| f.name == name)
        .nth(nth)
        .unwrap()
}

fn set(
    s: &mut DocStore,
    id: DocId,
    name: &str,
    nth: usize,
    value: FieldValue,
) -> Result<(), CoreError> {
    let f = field(s, id, name, nth);
    s.edit(
        id,
        EditOp::SetField {
            page: f.page,
            index: f.index,
            name: f.name.clone(),
            export: f.export.clone(),
            value,
        },
    )
    .map(|_| ())
}

fn reopen(s: &DocStore, id: DocId) -> (DocStore, DocId) {
    let mut s2 = store();
    let id2 = s2
        .open_bytes("copy.pdf", s.bytes(id).unwrap().to_vec(), None)
        .unwrap()
        .id;
    (s2, id2)
}

/// A non-white pixel inside `r` at scale 1 (72 dpi).
fn inked(s: &DocStore, id: DocId, page: u16, r: RectPt) -> bool {
    let img = s.render_page(id, page, 1.0, Rotation::R0).unwrap();
    let (x0, y0) = (r.x.max(0.0) as u32, r.y.max(0.0) as u32);
    let (x1, y1) = (
        ((r.x + r.w) as u32).min(img.width),
        ((r.y + r.h) as u32).min(img.height),
    );
    (y0..y1).any(|y| {
        (x0..x1).any(|x| img.rgba[((y * img.width + x) * 4) as usize..][..3] != [255, 255, 255])
    })
}

/// Content of the /AP /N stream of widget `index` on `page` (for buttons: the state named by /AS).
fn ap_n(bytes: &[u8], page: u32, index: usize) -> Option<String> {
    let doc = lopdf::Document::load_mem(bytes).unwrap();
    let p = doc.get_dictionary(doc.get_pages()[&(page + 1)]).unwrap();
    let annots = p.get_deref(b"Annots", &doc).unwrap().as_array().unwrap();
    let w = doc
        .dereference(&annots[index])
        .unwrap()
        .1
        .as_dict()
        .unwrap();
    let n = w
        .get_deref(b"AP", &doc)
        .ok()?
        .as_dict()
        .ok()?
        .get_deref(b"N", &doc)
        .ok()?;
    let n = match n {
        lopdf::Object::Dictionary(states) => states
            .get_deref(w.get(b"AS").ok()?.as_name().ok()?, &doc)
            .ok()?,
        n => n,
    };
    let s = n.as_stream().ok()?;
    Some(
        String::from_utf8_lossy(
            &s.decompressed_content()
                .unwrap_or_else(|_| s.content.clone()),
        )
        .into_owned(),
    )
}

#[test]
fn lists_fields() {
    let (s, id) = open("form.pdf", None);
    let f = s.fields(id).unwrap();
    assert_eq!(f.iter().filter(|f| f.page == 0).count(), 9);
    assert_eq!(f.iter().filter(|f| f.page == 1).count(), 1);
    assert!(f
        .windows(2)
        .all(|w| (w[0].page, w[0].index) < (w[1].page, w[1].index)));
    let get = |n: &str| f.iter().find(|x| x.name == n).unwrap();
    assert!(get("id").read_only && get("id").value == "A-001");
    assert!(!get("name").read_only);
    assert_eq!(
        get("country").options,
        ["Indonesia", "Malaysia", "Singapore"]
    );
    assert_eq!(get("country").kind, FieldKind::Combo);
    assert_eq!(get("lang").kind, FieldKind::List);
    assert_eq!(get("address").kind, FieldKind::Text { multiline: true });
    assert_eq!(get("name").kind, FieldKind::Text { multiline: false });
    assert_eq!(get("agree").kind, FieldKind::Checkbox);
    assert_eq!(
        f.iter()
            .filter(|x| x.name == "size" && x.kind == FieldKind::Radio && !x.checked)
            .count(),
        3
    );
    assert!(!get("agree").checked);
    assert_eq!(get("name").label, "Full name");
    assert_eq!(get("address").label, "address");
    // User space (72, 700)-(300, 720) on a 792 pt high page.
    assert_eq!(
        get("name").rect,
        RectPt {
            x: 72.0,
            y: 72.0,
            w: 228.0,
            h: 20.0
        }
    );
}

#[test]
fn set_each_kind_round_trips_with_ap() {
    let (mut s, id) = open("form.pdf", None);
    set(&mut s, id, "name", 0, FieldValue::Text("Budi".into())).unwrap();
    set(
        &mut s,
        id,
        "address",
        0,
        FieldValue::Text("Jl. Merdeka 1\nJakarta".into()),
    )
    .unwrap();
    set(&mut s, id, "agree", 0, FieldValue::Checked(true)).unwrap();
    set(&mut s, id, "size", 1, FieldValue::Checked(true)).unwrap();
    set(
        &mut s,
        id,
        "country",
        0,
        FieldValue::Choice("Malaysia".into()),
    )
    .unwrap();
    set(
        &mut s,
        id,
        "lang",
        0,
        FieldValue::Choice("Indonesian".into()),
    )
    .unwrap();

    let (s2, id2) = reopen(&s, id);
    let get = |n: &str, nth| field(&s2, id2, n, nth);
    assert_eq!(get("name", 0).value, "Budi");
    assert_eq!(get("address", 0).value, "Jl. Merdeka 1\nJakarta");
    assert!(get("agree", 0).checked);
    assert_eq!(
        [0, 1, 2].map(|i| get("size", i).checked),
        [false, true, false]
    );
    assert_eq!(get("country", 0).value, "Malaysia");
    assert_eq!(get("lang", 0).value, "Indonesian");

    let bytes = s.bytes(id).unwrap();
    for (n, nth, shows) in [
        ("name", 0, "(Budi) Tj"),
        ("address", 0, "(Jakarta) Tj"),
        ("country", 0, "(Malaysia) Tj"),
        ("lang", 0, "1 g"),
        ("agree", 0, "re f"),
        ("size", 1, "re f"),
    ] {
        let f = get(n, nth);
        let ap = ap_n(bytes, f.page as u32, f.index as usize);
        assert!(
            ap.as_deref().is_some_and(|a| a.contains(shows)),
            "{n}: {ap:?}"
        );
    }
    assert!(inked(&s2, id2, 0, get("name", 0).rect));
}

#[test]
fn text_value_round_trips_non_ascii() {
    let (mut s, id) = open("form.pdf", None);
    let v = "Jl. Sudirman 5, Café ü";
    set(&mut s, id, "name", 0, FieldValue::Text(v.into())).unwrap();
    assert_eq!(field(&s, id, "name", 0).value, v);
    let (s2, id2) = reopen(&s, id);
    assert_eq!(field(&s2, id2, "name", 0).value, v);
    // A PDF text string other viewers read: UTF-16BE with BOM.
    let doc = lopdf::Document::load_mem(s.bytes(id).unwrap()).unwrap();
    let name = doc
        .objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .find(|d| d.get(b"T").and_then(|t| t.as_str()).ok() == Some(b"name"))
        .unwrap();
    assert!(name
        .get(b"V")
        .unwrap()
        .as_str()
        .unwrap()
        .starts_with(b"\xFE\xFF"));
}

#[test]
fn field_rects_on_rotated_page() {
    let (mut s, id) = open("form.pdf", None);
    let size = s.info(id).unwrap().pages[1];
    assert!(
        size.width_pt > size.height_pt,
        "displayed page is landscape"
    );
    let r = field(&s, id, "note", 0).rect;
    assert!(
        r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= size.width_pt && r.y + r.h <= size.height_pt,
        "{r:?}"
    );
    assert!(
        r.h > r.w,
        "the 228x20 box stands upright on the turned page: {r:?}"
    );
    assert!(!inked(&s, id, 1, r));
    set(&mut s, id, "note", 0, FieldValue::Text("Catatan".into())).unwrap();
    assert!(inked(&s, id, 1, r));
}

#[test]
fn set_then_undo_restores_value() {
    let (mut s, id) = open("form.pdf", None);
    set(&mut s, id, "name", 0, FieldValue::Text("Budi".into())).unwrap();
    assert_eq!(field(&s, id, "name", 0).value, "Budi");
    assert!(s.undo(id).unwrap().is_some());
    assert_eq!(field(&s, id, "name", 0).value, "");
    assert!(!s.can_undo(id));
}

#[test]
fn clear_form_then_undo() {
    let (mut s, id) = open("form.pdf", None);
    set(&mut s, id, "name", 0, FieldValue::Text("Budi".into())).unwrap();
    set(&mut s, id, "agree", 0, FieldValue::Checked(true)).unwrap();
    set(&mut s, id, "size", 1, FieldValue::Checked(true)).unwrap();
    set(
        &mut s,
        id,
        "country",
        0,
        FieldValue::Choice("Malaysia".into()),
    )
    .unwrap();
    set(
        &mut s,
        id,
        "lang",
        0,
        FieldValue::Choice("Indonesian".into()),
    )
    .unwrap();
    set(&mut s, id, "note", 0, FieldValue::Text("Catatan".into())).unwrap();
    let before = s.fields(id).unwrap();

    s.edit(id, EditOp::ClearForm).unwrap();
    for f in s.fields(id).unwrap() {
        if f.name == "id" {
            assert_eq!(f.value, "A-001");
        } else {
            assert!(f.value.is_empty() && !f.checked, "{f:?}");
        }
    }
    s.undo(id).unwrap();
    assert_eq!(s.fields(id).unwrap(), before);
}

#[test]
fn rejects_read_only_and_bad_choice() {
    let (mut s, id) = open("form.pdf", None);
    let bad =
        |r: Result<(), CoreError>| assert!(matches!(r, Err(CoreError::InvalidEdit(_))), "{r:?}");
    bad(set(&mut s, id, "id", 0, FieldValue::Text("X".into())));
    bad(set(
        &mut s,
        id,
        "country",
        0,
        FieldValue::Choice("Japan".into()),
    ));
    bad(set(&mut s, id, "name", 0, FieldValue::Checked(true)));
    bad(set(&mut s, id, "agree", 0, FieldValue::Text("Yes".into())));
    bad(s
        .edit(
            id,
            EditOp::SetField {
                page: 0,
                index: 99,
                name: "x".into(),
                export: String::new(),
                value: FieldValue::Text("X".into()),
            },
        )
        .map(|_| ()));
    assert!(!s.can_undo(id));
    // A page with annotations but no form fields.
    let (mut s, id) = open("annotated.pdf", None);
    bad(s
        .edit(
            id,
            EditOp::SetField {
                page: 0,
                index: 0,
                name: "x".into(),
                export: String::new(),
                value: FieldValue::Text("X".into()),
            },
        )
        .map(|_| ()));
    bad(s.edit(id, EditOp::ClearForm).map(|_| ()));
    assert!(!s.can_undo(id));
}

#[test]
fn encrypted_doc_lists_but_refuses_form_edits() {
    let (mut s, id) = open("encrypted.pdf", Some("rahasia"));
    assert!(s.fields(id).unwrap().is_empty());
    let before = s.bytes(id).unwrap().to_vec();
    let r = s.edit(id, EditOp::ClearForm);
    assert!(
        matches!(&r, Err(CoreError::InvalidEdit(m)) if m == "form editing is not supported for password-protected files"),
        "{:?}",
        r.map(|_| ())
    );
    assert!(!s.can_undo(id));
    assert_eq!(s.bytes(id).unwrap(), before);
}

/// One text field `dup` (/T on the parent) with two widgets on page 0.
fn two_widget_field_pdf() -> Vec<u8> {
    use lopdf::{dictionary, Document, Object};
    let mut d = Document::with_version("1.7");
    let (pages, page, field) = (d.new_object_id(), d.new_object_id(), d.new_object_id());
    let w = |y: i64| {
        dictionary! { "Type" => "Annot", "Subtype" => "Widget", "P" => page, "Parent" => field, "F" => 4,
        "Rect" => vec![72.into(), y.into(), 300.into(), (y + 20).into()] }
    };
    let (w0, w1) = (d.add_object(w(700)), d.add_object(w(600)));
    d.objects.insert(field, Object::Dictionary(dictionary! { "FT" => "Tx", "T" => Object::string_literal("dup"), "Kids" => vec![w0.into(), w1.into()] }));
    d.objects.insert(page, Object::Dictionary(dictionary! { "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()], "Annots" => vec![w0.into(), w1.into()] }));
    d.objects.insert(
        pages,
        Object::Dictionary(
            dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] },
        ),
    );
    let helv = d.add_object(
        dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
    );
    let form = dictionary! { "Fields" => vec![field.into()], "DA" => Object::string_literal("/Helv 10 Tf 0 g"),
    "DR" => dictionary! { "Font" => dictionary! { "Helv" => helv } } };
    let root =
        d.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages, "AcroForm" => form });
    d.trailer.set("Root", root);
    let mut out = vec![];
    d.save_to(&mut out).unwrap();
    out
}

#[test]
fn value_goes_to_the_field_owning_several_widgets() {
    let mut s = store();
    let id = s
        .open_bytes("dup.pdf", two_widget_field_pdf(), None)
        .unwrap()
        .id;
    s.edit(
        id,
        EditOp::SetField {
            page: 0,
            index: 1,
            name: "dup".into(),
            export: String::new(),
            value: FieldValue::Text("Budi".into()),
        },
    )
    .unwrap();
    let f = s.fields(id).unwrap();
    assert_eq!(
        f.iter().map(|f| f.value.as_str()).collect::<Vec<_>>(),
        ["Budi", "Budi"]
    );
    for w in &f {
        assert!(inked(&s, id, 0, w.rect), "widget {}", w.index);
    }
}

/// form.pdf plus one unused object whose body does not parse; PDFium still opens it.
fn damaged_form_pdf() -> Vec<u8> {
    let mut d = lopdf::Document::load(fixture("form.pdf")).unwrap();
    d.add_object(lopdf::Object::string_literal("MARKERMARKER"));
    let mut out = vec![];
    d.save_to(&mut out).unwrap();
    let at = out
        .windows(14)
        .position(|w| w == b"(MARKERMARKER)")
        .unwrap();
    out[at..at + 14].copy_from_slice(b"<MARKERMARKER>"); // not hex: same length, so the xref stays valid
    out
}

/// Page 0 pixels at scale 1, with `r` painted white.
fn pixels_outside(s: &DocStore, id: DocId, r: RectPt) -> Vec<u8> {
    let mut img = s.render_page(id, 0, 1.0, Rotation::R0).unwrap();
    for y in r.y as u32..((r.y + r.h).ceil() as u32).min(img.height) {
        for x in r.x as u32..((r.x + r.w).ceil() as u32).min(img.width) {
            let i = ((y * img.width + x) * 4) as usize;
            img.rgba[i..i + 4].copy_from_slice(&[255; 4]);
        }
    }
    img.rgba
}

/// A lenient lopdf load would drop the damaged object and the rewrite would lose it. Form edits start from PDFium's
/// re-save instead, so the edit either fails cleanly or keeps everything PDFium sees.
#[test]
fn damaged_object_is_never_silently_dropped() {
    let bytes = damaged_form_pdf();
    assert!(lopdf::Document::load_mem(&bytes).is_ok());
    let mut s = store();
    let id = s.open_bytes("damaged.pdf", bytes.clone(), None).unwrap().id;
    let before = s.fields(id).unwrap();
    let name = field(&s, id, "name", 0);
    let px = pixels_outside(&s, id, name.rect);
    match set(&mut s, id, "name", 0, FieldValue::Text("Budi".into())) {
        Err(e) => {
            assert!(matches!(e, CoreError::InvalidEdit(_)), "{e:?}");
            assert_eq!(s.bytes(id).unwrap(), bytes);
            assert!(!s.can_undo(id));
        }
        Ok(()) => {
            let mut want = before.clone();
            want[name.index as usize].value = "Budi".into();
            assert_eq!(s.fields(id).unwrap(), want);
            assert_eq!(s.info(id).unwrap().page_count, 2);
            assert!(
                pixels_outside(&s, id, name.rect) == px,
                "page 0 changed outside the edited field"
            );
        }
    }
}

#[test]
fn wrong_xref_offset_still_fills() {
    let mut bytes = std::fs::read(fixture("form.pdf")).unwrap();
    let at = bytes
        .windows(15)
        .position(|w| w == b"startxref\n2754\n")
        .unwrap()
        + 10;
    bytes[at..at + 4].copy_from_slice(b"2750");
    let strict = lopdf::LoadOptions {
        strict: true,
        ..Default::default()
    };
    assert!(
        lopdf::Document::load_mem_with_options(&bytes, strict).is_err(),
        "fixture: xref really is off"
    );
    let mut s = store();
    let id = s.open_bytes("bad-xref.pdf", bytes, None).unwrap().id;
    set(&mut s, id, "name", 0, FieldValue::Text("Budi".into())).unwrap();
    let (s2, id2) = reopen(&s, id);
    assert_eq!(field(&s2, id2, "name", 0).value, "Budi");
}

#[test]
fn clear_form_with_nothing_to_clear_is_refused() {
    let (mut s, id) = open("form.pdf", None);
    let r = s.edit(id, EditOp::ClearForm).map(|_| ());
    assert!(
        matches!(&r, Err(CoreError::InvalidEdit(m)) if m == "nothing to clear"),
        "{r:?}"
    );
    assert!(!s.can_undo(id));
}

/// Radio group `r` (Ff `ff`) with three buttons on page 0; the first two share the on-state `A`.
fn shared_radio_pdf(ff: i64) -> Vec<u8> {
    use lopdf::{dictionary, Document, Object, Stream};
    let mut d = Document::with_version("1.7");
    let (pages, page, field) = (d.new_object_id(), d.new_object_id(), d.new_object_id());
    let mut kids = vec![];
    for (i, st) in ["A", "A", "B"].iter().enumerate() {
        let on = d.add_object(Stream::new(dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 14.into(), 14.into()]}, b"0 g 4 4 6 6 re f".to_vec()));
        let off = d.add_object(Stream::new(dictionary! {"Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), 14.into(), 14.into()]}, vec![]));
        let x = 72 + 28 * i as i64;
        kids.push(Object::Reference(d.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Widget", "P" => page, "Parent" => field, "F" => 4, "AS" => "Off",
            "Rect" => vec![x.into(), 700.into(), (x + 14).into(), 714.into()],
            "AP" => dictionary! { "N" => dictionary! { *st => on, "Off" => off } },
        })));
    }
    d.objects.insert(field, Object::Dictionary(dictionary! { "FT" => "Btn", "T" => Object::string_literal("r"), "Ff" => ff, "V" => "Off", "Kids" => kids.clone() }));
    d.objects.insert(
        page,
        Object::Dictionary(dictionary! { "Type" => "Page", "Parent" => pages,
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()], "Annots" => kids }),
    );
    d.objects.insert(
        pages,
        Object::Dictionary(
            dictionary! { "Type" => "Pages", "Count" => 1, "Kids" => vec![page.into()] },
        ),
    );
    let root = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages, "AcroForm" => dictionary! { "Fields" => vec![field.into()] } });
    d.trailer.set("Root", root);
    let mut out = vec![];
    d.save_to(&mut out).unwrap();
    out
}

#[test]
fn radio_selects_only_the_chosen_button_unless_in_unison() {
    const RADIO: i64 = 1 << 15;
    for (ff, want) in [
        (RADIO, [false, true, false]),
        (RADIO | 1 << 25, [true, true, false]),
    ] {
        let mut s = store();
        let id = s
            .open_bytes("r.pdf", shared_radio_pdf(ff), None)
            .unwrap()
            .id;
        s.edit(
            id,
            EditOp::SetField {
                page: 0,
                index: 1,
                name: "r".into(),
                export: "A".into(),
                value: FieldValue::Checked(true),
            },
        )
        .unwrap();
        let got: Vec<bool> = s.fields(id).unwrap().iter().map(|f| f.checked).collect();
        assert_eq!(got, want, "Ff {ff}");
    }
}

#[test]
fn radio_buttons_have_export_names() {
    let (s, id) = open("form.pdf", None);
    let f = s.fields(id).unwrap();
    let names: Vec<_> = f.iter().filter(|x| x.kind == FieldKind::Radio).map(|x| x.export.as_str()).collect();
    assert_eq!(names, ["S", "M", "L"]);
    assert!(f.iter().filter(|x| x.kind != FieldKind::Radio).all(|x| x.export.is_empty()));
}

/// form.pdf with a Note annotation in front of page 0's widgets in /Annots.
fn note_first_form_pdf() -> Vec<u8> {
    use lopdf::{dictionary, Object};
    let mut d = lopdf::Document::load(fixture("form.pdf")).unwrap();
    let page = d.get_pages()[&1];
    let note = d.add_object(dictionary! { "Type" => "Annot", "Subtype" => "Text", "F" => 4,
        "Rect" => vec![500.into(), 750.into(), 520.into(), 770.into()], "Contents" => Object::string_literal("hi") });
    let p = d.get_object_mut(page).unwrap().as_dict_mut().unwrap();
    let mut annots = match p.get(b"Annots").unwrap() {
        Object::Array(a) => a.clone(),
        o => panic!("/Annots by reference: {o:?}"),
    };
    annots.insert(0, note.into());
    p.set("Annots", annots);
    let mut out = vec![];
    d.save_to(&mut out).unwrap();
    out
}

#[test]
fn stale_field_index_after_annot_delete_is_refused() {
    let mut s = store();
    let id = s
        .open_bytes("n.pdf", note_first_form_pdf(), None)
        .unwrap()
        .id;
    let before = s.fields(id).unwrap();
    // two editable text fields next to each other in /Annots: a stale index of the first names the second
    let k = (0..before.len() - 1)
        .find(|&k| {
            let (a, b) = (&before[k], &before[k + 1]);
            a.page == 0
                && b.page == 0
                && b.index == a.index + 1
                && !a.read_only
                && !b.read_only
                && matches!(a.kind, FieldKind::Text { .. })
                && matches!(b.kind, FieldKind::Text { .. })
        })
        .expect("two adjacent text fields");
    let stale = before[k].clone();
    s.edit(id, EditOp::DeleteAnnot { page: 0, index: 0 })
        .unwrap();
    let after_delete = s.bytes(id).unwrap().to_vec();
    let r = s.edit(
        id,
        EditOp::SetField {
            page: stale.page,
            index: stale.index,
            name: stale.name.clone(),
            export: stale.export.clone(),
            value: FieldValue::Text("Budi".into()),
        },
    );
    assert!(
        matches!(r, Err(CoreError::InvalidEdit(_))),
        "{:?}",
        r.map(|_| ())
    );
    assert_eq!(s.bytes(id).unwrap(), after_delete, "nothing written");
    assert!(s.fields(id).unwrap().iter().all(|f| f.value != "Budi"));
    s.undo(id).unwrap(); // the only undo step is the delete
    assert!(!s.can_undo(id));
}

#[test]
fn radio_with_another_buttons_export_is_refused() {
    let (mut s, id) = open("form.pdf", None);
    let m = field(&s, id, "size", 1);
    let r = s.edit(
        id,
        EditOp::SetField {
            page: m.page,
            index: m.index,
            name: m.name,
            export: "L".into(),
            value: FieldValue::Checked(true),
        },
    );
    assert!(
        matches!(r, Err(CoreError::InvalidEdit(_))),
        "{:?}",
        r.map(|_| ())
    );
    assert!(!s.can_undo(id));
}

#[test]
fn doc_without_form_lists_no_fields() {
    let (s, id) = open("hello-3p.pdf", None);
    assert!(s.fields(id).unwrap().is_empty());
}
