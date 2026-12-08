//! Task 1 spike (fill & sign): after changing form field values, does the saved file carry an /AP
//! that shows the new value, and how can combo/list selections be changed?
mod common;
use common::{fixture, lib_dir};
use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use pdfium_render::prelude::*;
use std::sync::{Mutex, MutexGuard, OnceLock};

static LOCK: Mutex<()> = Mutex::new(());
static PDFIUM: OnceLock<Pdfium> = OnceLock::new();

fn pdfium() -> (MutexGuard<'static, ()>, &'static Pdfium) {
    let g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = PDFIUM.get_or_init(|| {
        Pdfium::new(Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&lib_dir())).unwrap())
    });
    (g, p)
}

/// Writes tests/fixtures/form.pdf. Run once: `cargo test -p pdf-core --test form_spike -- --ignored`.
#[test]
#[ignore]
fn make_form_fixture() {
    let mut d = Document::with_version("1.7");
    d.trailer.set("ID", vec![Object::string_literal(b"form-fixture-id0".to_vec()), Object::string_literal(b"form-fixture-id1".to_vec())]);
    let pages_id = d.new_object_id();
    let helv = d.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" });
    let (p0, p1) = (d.new_object_id(), d.new_object_id());
    let rect = |x: i64, y: i64, w: i64, h: i64| Object::Array(vec![x.into(), y.into(), (x + w).into(), (y + h).into()]);
    let ap = |d: &mut Document, w: i64, h: i64, content: &str| {
        d.add_object(Stream::new(
            dictionary! { "Type" => "XObject", "Subtype" => "Form", "BBox" => vec![0.into(), 0.into(), w.into(), h.into()] },
            content.as_bytes().to_vec(),
        ))
    };
    let s = Object::string_literal;
    let mut fields = vec![];
    let mut annots0 = vec![];
    // Text fields: `name` has the empty /Tx AP Acrobat writes; `address` has none.
    let empty_tx = ap(&mut d, 228, 20, "/Tx BMC EMC");
    let widget = |page, r: Object| dictionary! { "Type" => "Annot", "Subtype" => "Widget", "P" => page, "Rect" => r, "F" => 4 };
    let mut name = widget(p0, rect(72, 700, 228, 20));
    name.extend(&dictionary! { "FT" => "Tx", "T" => s("name"), "TU" => s("Full name"), "AP" => dictionary! { "N" => empty_tx } });
    let mut address = widget(p0, rect(72, 620, 228, 60));
    address.extend(&dictionary! { "FT" => "Tx", "T" => s("address"), "Ff" => 4096 });
    let on = ap(&mut d, 14, 14, "0 g 3 3 8 8 re f");
    let off = ap(&mut d, 14, 14, "");
    let mut agree = widget(p0, rect(72, 580, 14, 14));
    agree.extend(&dictionary! { "FT" => "Btn", "T" => s("agree"), "V" => "Off", "AS" => "Off",
        "AP" => dictionary! { "N" => dictionary! { "Yes" => on, "Off" => off } } });
    let mut id = widget(p0, rect(72, 400, 128, 18));
    id.extend(&dictionary! { "FT" => "Tx", "T" => s("id"), "Ff" => 1, "V" => s("A-001") });
    let mut country = widget(p0, rect(72, 500, 128, 18));
    country.extend(&dictionary! { "FT" => "Ch", "T" => s("country"), "Ff" => 131072,
        "Opt" => vec![s("Indonesia"), s("Malaysia"), s("Singapore")] });
    let mut lang = widget(p0, rect(72, 440, 128, 40));
    lang.extend(&dictionary! { "FT" => "Ch", "T" => s("lang"), "Opt" => vec![s("English"), s("Indonesian")] });
    for f in [name, address, agree, country, lang, id] {
        let o = d.add_object(f);
        fields.push(o);
        annots0.push(o);
    }
    // Radio group `size` (Radio | NoToggleToOff), kids S/M/L with their own on/off AP.
    let size = d.new_object_id();
    let mut kids = vec![];
    for (i, k) in ["S", "M", "L"].iter().enumerate() {
        let on = ap(&mut d, 14, 14, "0 g 4 4 6 6 re f");
        let off = ap(&mut d, 14, 14, "");
        let mut w = widget(p0, rect(72 + 28 * i as i64, 540, 14, 14));
        w.extend(&dictionary! { "Parent" => size, "AS" => "Off", "AP" => dictionary! { "N" => dictionary! { *k => on, "Off" => off } } });
        let o = d.add_object(w);
        kids.push(Object::Reference(o));
        annots0.push(o);
    }
    d.objects.insert(size, Object::Dictionary(dictionary! { "FT" => "Btn", "T" => s("size"), "Ff" => 49152, "V" => "Off", "Kids" => kids }));
    fields.push(size);
    let mut note = widget(p1, rect(72, 700, 228, 20));
    note.extend(&dictionary! { "FT" => "Tx", "T" => s("note") });
    let note = d.add_object(note);
    fields.push(note);

    let media = vec![0.into(), 0.into(), 612.into(), 792.into()];
    let refs = |v: Vec<ObjectId>| v.into_iter().map(Object::Reference).collect::<Vec<_>>();
    d.objects.insert(p0, Object::Dictionary(dictionary! { "Type" => "Page", "Parent" => pages_id, "MediaBox" => media.clone(), "Annots" => refs(annots0) }));
    d.objects.insert(p1, Object::Dictionary(dictionary! { "Type" => "Page", "Parent" => pages_id, "MediaBox" => media, "Rotate" => 90, "Annots" => vec![Object::Reference(note)] }));
    d.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Count" => 2, "Kids" => vec![p0.into(), p1.into()] }));
    let form = dictionary! { "Fields" => refs(fields), "DA" => s("/Helv 10 Tf 0 g"), "DR" => dictionary! { "Font" => dictionary! { "Helv" => helv } } };
    let root = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id, "AcroForm" => form });
    d.trailer.set("Root", root);
    d.save(fixture("form.pdf")).unwrap();
}

/// Per widget (both pages): (field name, /V of the field, /AS, decoded /AP /N for the current state).
/// Radio kids are named `size.<on-state>`.
fn report(bytes: &[u8]) -> Vec<(String, String, String, Option<String>)> {
    let doc = Document::load_mem(bytes).unwrap();
    let txt = |o: &Object| match o {
        Object::String(b, _) => String::from_utf8_lossy(b).into_owned(),
        Object::Name(n) => format!("/{}", String::from_utf8_lossy(n)),
        o => format!("{o:?}"),
    };
    let mut out = vec![];
    for (_, pid) in doc.get_pages() {
        let page = doc.get_dictionary(pid).unwrap();
        let Ok(annots) = page.get(b"Annots").and_then(|o| doc.dereference(o)).and_then(|(_, o)| o.as_array()) else { continue };
        for a in annots {
            let w = doc.dereference(a).unwrap().1.as_dict().unwrap();
            let parent = w.get(b"Parent").ok().and_then(|p| doc.dereference(p).ok()).and_then(|(_, o)| o.as_dict().ok());
            let field = if w.has(b"T") { w } else { parent.unwrap() };
            let mut name = txt(field.get(b"T").unwrap());
            let ap_n = w.get(b"AP").ok().and_then(|o| doc.dereference(o).ok()).and_then(|(_, o)| o.as_dict().ok())
                .and_then(|ap| ap.get(b"N").ok()).and_then(|n| doc.dereference(n).ok()).map(|(_, o)| o);
            if !w.has(b"T") {
                let st = ap_n.and_then(|n| n.as_dict().ok()).and_then(|n| n.iter().map(|(k, _)| k.clone()).find(|k| k != b"Off"));
                name = format!("{name}.{}", String::from_utf8_lossy(&st.unwrap_or_default()));
            }
            let v = field.get(b"V").map(txt).unwrap_or_default();
            let as_ = w.get(b"AS").ok();
            let stream = match (ap_n, as_) {
                (Some(Object::Dictionary(states)), Some(Object::Name(s))) => states.get(s).ok().and_then(|o| doc.dereference(o).ok()).map(|(_, o)| o),
                (n, _) => n,
            };
            let content = stream.and_then(|o| o.as_stream().ok())
                .map(|s| String::from_utf8_lossy(&s.decompressed_content().unwrap_or_else(|_| s.content.clone())).into_owned());
            out.push((name, v, as_.map(txt).unwrap_or_default(), content));
        }
    }
    out
}

/// Runs `f` on the `nth` widget (0-based) of field `name` on page `page`.
fn with_field(doc: &PdfDocument, page: u16, name: &str, nth: usize, f: impl FnOnce(&mut PdfFormField)) {
    let p = doc.pages().get(page).unwrap();
    let mut a = p.annotations().iter()
        .filter(|a| a.as_form_field().and_then(|f| f.name()).as_deref() == Some(name))
        .nth(nth).unwrap();
    f(a.as_form_field_mut().unwrap());
}

/// Fills through the public pdfium-render setters (there are none for combo/list).
fn fill_pdfium(doc: &PdfDocument) {
    with_field(doc, 0, "name", 0, |f| f.as_text_field_mut().unwrap().set_value("Budi").unwrap());
    with_field(doc, 0, "address", 0, |f| f.as_text_field_mut().unwrap().set_value("Jl. Merdeka 1\nJakarta").unwrap());
    with_field(doc, 0, "agree", 0, |f| f.as_checkbox_field_mut().unwrap().set_checked(true).unwrap());
    with_field(doc, 0, "size", 1, |f| f.as_radio_button_field_mut().unwrap().set_checked().unwrap());
    with_field(doc, 1, "note", 0, |f| f.as_text_field_mut().unwrap().set_value("Catatan").unwrap());
}

/// Scratch render of every page with form data (FPDF_FFLDraw), like `ensure_ap` for annotations.
fn scratch_render(doc: &PdfDocument) {
    let cfg = PdfRenderConfig::new().set_target_size(100, 100).render_form_data(true).render_annotations(true);
    for p in doc.pages().iter() {
        p.render_with_config(&cfg).unwrap();
    }
}

/// Non-white pixels inside field rect `r` ([x0, y0, x1, y1] in PDF points) on `page` of a freshly
/// opened `bytes`, rendered at 200 dpi the way the app does (`render_form_data(true)`).
fn ink_px(p: &Pdfium, bytes: &[u8], page: u16, r: [f32; 4]) -> usize {
    let doc = p.load_pdf_from_byte_slice(bytes, None).unwrap();
    let pg = doc.pages().get(page).unwrap();
    let k = 200.0 / 72.0;
    let (w, h) = ((pg.width().value * k) as usize, (pg.height().value * k) as usize);
    let cfg = PdfRenderConfig::new().set_target_size(w as i32, h as i32).set_clear_color(PdfColor::WHITE)
        .render_form_data(true).render_annotations(true);
    let px = pg.render_with_config(&cfg).unwrap().as_rgba_bytes();
    // Device box: /Rotate 90 maps user (x, y) to device (y, x); otherwise only y flips (Letter, 792 pt high).
    let (dx, dy) = if pg.rotation().unwrap() == PdfPageRenderRotation::Degrees90 {
        ((r[1], r[3]), (r[0], r[2]))
    } else {
        ((r[0], r[2]), (792.0 - r[3], 792.0 - r[1]))
    };
    let mut n = 0;
    for y in (dy.0 * k) as usize..((dy.1 * k) as usize).min(h) {
        for x in (dx.0 * k) as usize..((dx.1 * k) as usize).min(w) {
            let i = (y * w + x) * 4;
            n += (px[i..i + 3] != [255, 255, 255]) as usize;
        }
    }
    n
}

/// (field, page, rect, value written, text the AP must show).
const FIELDS: [(&str, u16, [f32; 4], &str); 7] = [
    ("name", 0, [72.0, 700.0, 300.0, 720.0], "(Budi) Tj"),
    ("address", 0, [72.0, 620.0, 300.0, 680.0], "(Jakarta) Tj"),
    ("note", 1, [72.0, 700.0, 300.0, 720.0], "(Catatan) Tj"),
    ("country", 0, [72.0, 500.0, 200.0, 518.0], "(Malaysia) Tj"),
    // A list AP draws every option; only the selected one is highlighted with white text.
    ("lang", 0, [72.0, 440.0, 200.0, 480.0], "\n1 g\n"),
    ("agree", 0, [72.0, 580.0, 86.0, 594.0], "0 g 3 3 8 8 re f"),
    ("size.M", 0, [100.0, 540.0, 114.0, 554.0], "0 g 4 4 6 6 re f"),
];

/// Per FIELDS row: (V, AS, AP shows the new value, drawn px when reopened).
fn table(p: &Pdfium, label: &str, bytes: &[u8]) -> Vec<(String, String, bool, usize)> {
    let rep = report(bytes);
    eprintln!("== {label}");
    FIELDS.iter().map(|(name, page, r, shows)| {
        let row = rep.iter().find(|x| x.0 == *name).unwrap();
        let ap = row.3.as_deref().is_some_and(|c| c.contains(shows));
        let px = ink_px(p, bytes, *page, *r);
        eprintln!("  {name:<8} V={:<26} AS={:<8} AP={ap:<5} px={px}", format!("{:?}", row.1), row.2);
        (row.1.clone(), row.2.clone(), ap, px)
    }).collect()
}

/// The lopdf path: set /V (string for text/choice, name for buttons), /AS on button widgets, and
/// drop the /AP of text/choice widgets so PDFium regenerates it. `need_app` also sets /NeedAppearances.
fn fill_lopdf(bytes: &[u8], need_app: bool) -> Vec<u8> {
    let mut d = Document::load_mem(bytes).unwrap();
    let text = [("name", "Budi"), ("address", "Jl. Merdeka 1\nJakarta"), ("note", "Catatan"), ("country", "Malaysia"), ("lang", "Indonesian")];
    let ids: Vec<ObjectId> = d.objects.keys().copied().collect();
    for id in ids {
        let Ok(f) = d.get_dictionary(id) else { continue };
        let t = f.get(b"T").and_then(|t| t.as_str()).map(|t| t.to_vec()).unwrap_or_default();
        let kids: Vec<ObjectId> = f.get(b"Kids").and_then(|k| k.as_array()).map(|k| k.iter().filter_map(|o| o.as_reference().ok()).collect()).unwrap_or_default();
        let f = d.get_dictionary_mut(id).unwrap();
        if let Some((_, v)) = text.iter().find(|(n, _)| n.as_bytes() == t) {
            f.set("V", Object::string_literal(*v));
            f.remove(b"AP");
        } else if t == b"agree" {
            f.set("V", Object::Name(b"Yes".to_vec()));
            f.set("AS", Object::Name(b"Yes".to_vec()));
        } else if t == b"size" {
            f.set("V", Object::Name(b"M".to_vec()));
            for k in kids {
                let w = d.get_dictionary_mut(k).unwrap();
                let on = w.get(b"AP").and_then(|a| a.as_dict()).and_then(|a| a.get(b"N")).and_then(|n| n.as_dict()).is_ok_and(|n| n.has(b"M"));
                w.set("AS", Object::Name(if on { b"M".to_vec() } else { b"Off".to_vec() }));
            }
        }
    }
    if need_app {
        let root = d.trailer.get(b"Root").unwrap().as_reference().unwrap();
        let cat = d.get_dictionary_mut(root).unwrap();
        cat.get_mut(b"AcroForm").unwrap().as_dict_mut().unwrap().set("NeedAppearances", true);
    }
    let mut out = vec![];
    d.save_to(&mut out).unwrap();
    out
}

fn ap_of(bytes: &[u8], name: &str) -> Option<String> {
    report(bytes).into_iter().find(|r| r.0 == name).and_then(|r| r.3)
}

#[test]
fn pdfium_setters_leave_ap_stale() {
    let (_g, p) = pdfium();
    let src = std::fs::read(fixture("form.pdf")).unwrap();
    let doc = p.load_pdf_from_byte_slice(&src, None).unwrap();
    fill_pdfium(&doc);
    let a = doc.save_to_bytes().unwrap();
    let doc = p.load_pdf_from_byte_slice(&src, None).unwrap();
    fill_pdfium(&doc);
    scratch_render(&doc);
    let b = doc.save_to_bytes().unwrap();
    let c = p.load_pdf_from_byte_slice(&a, None).unwrap().save_to_bytes().unwrap();
    let (ta, tb, tc) = (table(p, "(a) set + save", &a), table(p, "(b) set + render + save", &b), table(p, "(c) (a) + reopen + save", &c));

    for t in [&ta, &tb, &tc] {
        assert_eq!(t[0].0, "Budi");
        // `name` keeps its stale empty AP in every variant, so even PDFium draws it blank after reopening.
        assert!(!t[0].2 && t[0].3 == 0, "name: {:?}", t[0]);
        // Checkbox: /V and /AS are written as *strings* "(/Yes)" (FPDFAnnot_SetStringValue), not names,
        // so the /Yes appearance is never selected.
        assert_eq!((t[5].0.as_str(), t[5].1.as_str(), t[5].2), ("/Yes", "/Yes", false));
        // Radio M.set_checked() copies the widget's current /AS (Off) into the kid's /V: nothing changes.
        assert_eq!((t[6].0.as_str(), t[6].1.as_str(), t[6].2), ("/Off", "/Off", false));
        // No setter for combo/list.
        assert_eq!((t[3].0.as_str(), t[4].0.as_str()), ("", ""));
    }
    let raw = Document::load_mem(&a).unwrap();
    let agree = raw.objects.values().filter_map(|o| o.as_dict().ok()).find(|d| d.get(b"T").and_then(|t| t.as_str()).ok() == Some(b"agree")).unwrap();
    assert!(matches!(agree.get(b"AS").unwrap(), Object::String(..)));
    // Text fields *without* an AP get one (with the new value) only when the page was rendered before saving.
    for i in [1, 2] {
        assert!(!ta[i].2 && tb[i].2 && !tc[i].2, "{}", FIELDS[i].0);
        assert!(ta[i].3 > 500 && tb[i].3 > 500, "{}", FIELDS[i].0); // reopened PDFium draws them anyway
    }
}

#[test]
fn lopdf_value_then_render_writes_ap() {
    let (_g, p) = pdfium();
    let src = std::fs::read(fixture("form.pdf")).unwrap();
    let l = fill_lopdf(&src, false);
    let a = p.load_pdf_from_byte_slice(&l, None).unwrap().save_to_bytes().unwrap();
    let doc = p.load_pdf_from_byte_slice(&l, None).unwrap();
    scratch_render(&doc);
    let b = doc.save_to_bytes().unwrap();
    let c = p.load_pdf_from_byte_slice(&b, None).unwrap().save_to_bytes().unwrap();
    let (ta, tb, tc) = (table(p, "(lopdf a) set + reopen + save", &a), table(p, "(lopdf b) + render + save", &b), table(p, "(lopdf c) (b) + reopen + save", &c));
    for i in 0..5 {
        assert!(!ta[i].2, "{}: no AP without render", FIELDS[i].0);
    }
    for t in [&tb, &tc] {
        for (i, (name, ..)) in FIELDS.iter().enumerate() {
            assert!(t[i].2, "{name}: AP shows the new value");
            assert!(t[i].3 > 100, "{name}: drawn px {}", t[i].3);
        }
    }
    // Custom on/off APs are kept as written (no NeedAppearances).
    assert_eq!(ap_of(&b, "agree").as_deref(), Some("0 g 3 3 8 8 re f"));
    // PDFium reads every value back.
    let doc = p.load_pdf_from_byte_slice(&b, None).unwrap();
    let get = |page: u16, name: &str, nth: usize| {
        let pg = doc.pages().get(page).unwrap();
        let a = pg.annotations().iter().filter(|a| a.as_form_field().and_then(|f| f.name()).as_deref() == Some(name)).nth(nth).unwrap();
        let f = a.as_form_field().unwrap();
        match f.field_type() {
            PdfFormFieldType::Checkbox => f.as_checkbox_field().unwrap().is_checked().unwrap().to_string(),
            PdfFormFieldType::RadioButton => f.as_radio_button_field().unwrap().is_checked().unwrap().to_string(),
            PdfFormFieldType::ComboBox => f.as_combo_box_field().unwrap().value().unwrap_or_default(),
            PdfFormFieldType::ListBox => f.as_list_box_field().unwrap().value().unwrap_or_default(),
            _ => f.as_text_field().unwrap().value().unwrap_or_default(),
        }
    };
    assert_eq!(get(0, "name", 0), "Budi");
    assert_eq!(get(0, "address", 0), "Jl. Merdeka 1\nJakarta");
    assert_eq!(get(1, "note", 0), "Catatan");
    assert_eq!(get(0, "country", 0), "Malaysia");
    assert_eq!(get(0, "lang", 0), "Indonesian");
    assert_eq!(get(0, "agree", 0), "true");
    assert_eq!((get(0, "size", 0), get(0, "size", 1), get(0, "size", 2)), ("false".into(), "true".into(), "false".into()));
}

#[test]
fn need_appearances_replaces_button_ap() {
    let (_g, p) = pdfium();
    let src = std::fs::read(fixture("form.pdf")).unwrap();
    let doc = p.load_pdf_from_byte_vec(fill_lopdf(&src, true), None).unwrap();
    scratch_render(&doc);
    let b = doc.save_to_bytes().unwrap();
    let t = table(p, "(lopdf + NeedAppearances) + render + save", &b);
    for i in 0..5 {
        assert!(t[i].2, "{}", FIELDS[i].0);
    }
    // With /NeedAppearances true PDFium regenerates *every* widget, replacing the file's own
    // checkbox/radio look with its default check mark.
    let agree = ap_of(&b, "agree").unwrap();
    assert!(!agree.contains("0 g 3 3 8 8 re f") && agree.contains(" c\n"), "{agree}");
}
