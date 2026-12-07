#![allow(dead_code)] // each test binary uses a different subset
use lopdf::{
    dictionary,
    encryption::crypt_filters::{Aes256CryptFilter, CryptFilter},
    Document, EncryptionState, EncryptionVersion, Object, ObjectId, Permissions, Stream,
};
use pdf_core::DocStore;
use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::Arc};

pub fn lib_dir() -> PathBuf {
    std::env::var_os("PDFIUM_DIR").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/pdfium")
            .join(pdf_core::platform_dir())
    })
}

pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

pub fn store() -> DocStore {
    pdf_core::init(&lib_dir()).unwrap();
    DocStore::new()
}

fn new_doc() -> (Document, ObjectId) {
    let mut doc = Document::with_version("1.7");
    // Fixed /ID: encryption needs one, and fixtures stay deterministic.
    doc.trailer.set(
        "ID",
        Object::Array(vec![
            Object::string_literal(b"0123456789abcdef"),
            Object::string_literal(b"fedcba9876543210"),
        ]),
    );
    let pages_id = doc.new_object_id();
    (doc, pages_id)
}

fn finish(mut doc: Document, pages_id: ObjectId, kids: Vec<ObjectId>, outlines: Option<ObjectId>, title: Option<&str>) -> Document {
    let n = kids.len() as i64;
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages", "Count" => n,
            "Kids" => kids.into_iter().map(Object::Reference).collect::<Vec<_>>(),
        }),
    );
    let mut cat = dictionary! { "Type" => "Catalog", "Pages" => pages_id };
    if let Some(o) = outlines {
        cat.set("Outlines", o);
    }
    let root = doc.add_object(cat);
    doc.trailer.set("Root", root);
    if let Some(t) = title {
        let info = doc.add_object(dictionary! { "Title" => Object::string_literal(t) });
        doc.trailer.set("Info", info);
    }
    doc
}

/// Text PDF: one page per `(width_pt, height_pt, text)`, text at x=72, y=height-82, Helvetica 24.
fn text_doc(pages: &[(f32, f32, &str)], title: Option<&str>, outline: bool) -> Document {
    let (mut doc, pages_id) = new_doc();
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
    let mut kids = vec![];
    for (w, h, text) in pages {
        let content = format!("BT /F1 24 Tf 72 {} Td ({}) Tj ET", h - 82.0, text);
        let cid = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
        kids.push(doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), (*w).into(), (*h).into()],
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
            "Contents" => cid,
        }));
    }
    let outlines = outline.then(|| {
        // Bab 1 -> p0, Bab 2 -> p1 (child Bab 2.1 -> p2)
        let root = doc.new_object_id();
        let (b1, b2, b21) = (doc.new_object_id(), doc.new_object_id(), doc.new_object_id());
        let dest = |i: usize| vec![Object::Reference(kids[i]), "Fit".into()];
        doc.objects.insert(root, Object::Dictionary(dictionary! {
            "Type" => "Outlines", "First" => b1, "Last" => b2, "Count" => 3 }));
        doc.objects.insert(b1, Object::Dictionary(dictionary! {
            "Title" => Object::string_literal("Bab 1"), "Parent" => root, "Next" => b2, "Dest" => dest(0) }));
        doc.objects.insert(b2, Object::Dictionary(dictionary! {
            "Title" => Object::string_literal("Bab 2"), "Parent" => root, "Prev" => b1,
            "First" => b21, "Last" => b21, "Count" => 1, "Dest" => dest(1) }));
        doc.objects.insert(b21, Object::Dictionary(dictionary! {
            "Title" => Object::string_literal("Bab 2.1"), "Parent" => b2, "Dest" => dest(2) }));
        root
    });
    finish(doc, pages_id, kids, outlines, title)
}

pub fn write_text_pdf(path: &Path, pages: &[(f32, f32, &str)]) {
    text_doc(pages, None, false).save(path).unwrap();
}

const HELLO: [(f32, f32, &str); 3] = [
    (595.0, 842.0, "Halo Dunia halaman 1"),
    (842.0, 595.0, "Halo Dunia halaman 2"),
    (595.0, 842.0, "Halo Dunia halaman 3"),
];

fn encrypt_to(mut doc: Document, path: &Path, user: &str, owner: &str) {
    let filters: BTreeMap<Vec<u8>, Arc<dyn CryptFilter>> = BTreeMap::from([(b"StdCF".to_vec(), Arc::new(Aes256CryptFilter) as _)]);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: filters,
        file_encryption_key: &[0x42; 32], // fixed: deterministic fixture, not a secret
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: owner,
        user_password: user,
        permissions: Permissions::all(),
    })
    .unwrap();
    doc.encrypt(&state).unwrap();
    doc.save(path).unwrap();
}

/// One page with a /Text note (Lama, Andi, /M only) and a /Link annotation.
pub fn write_annotated_pdf(path: &Path) {
    let mut d = text_doc(&[(595.0, 842.0, "Halo Dunia halaman 1")], None, false);
    let rect = |x: i64, y: i64| Object::Array(vec![x.into(), y.into(), (x + 20).into(), (y + 20).into()]);
    let note = d.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Text", "Rect" => rect(100, 700),
        "Contents" => Object::string_literal("Lama"), "T" => Object::string_literal("Andi"),
        "M" => Object::string_literal("D:20250101120000"),
    });
    let link = d.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Link", "Rect" => rect(200, 700),
        "A" => dictionary! { "S" => "URI", "URI" => Object::string_literal("https://example.com") },
    });
    let page = d.get_pages()[&1];
    d.get_object_mut(page).unwrap().as_dict_mut().unwrap().set("Annots", vec![note.into(), link.into()]);
    d.save(path).unwrap();
}

/// One page, two lines of Helvetica 24 with 28 pt leading (baselines 82 and 110 pt from the top).
pub fn write_two_lines_pdf(path: &Path) {
    let mut d = text_doc(&[(595.0, 842.0, "x")], None, false);
    for o in d.objects.values_mut() {
        if let Object::Stream(st) = o {
            st.set_plain_content(b"BT /F1 24 Tf 72 760 Td (Baris pertama di sini) Tj 0 -28 Td (Baris kedua di sini) Tj ET".to_vec());
        }
    }
    d.save(path).unwrap();
}

/// Writes every fixture into `dir` (encryption done by lopdf, no qpdf needed).
pub fn regenerate_fixtures(dir: &Path) {
    let title = Some("Contoh Tiga Halaman");
    text_doc(&HELLO, title, false).save(dir.join("hello-3p.pdf")).unwrap();
    text_doc(&HELLO, title, true).save(dir.join("outline.pdf")).unwrap();

    let (mut doc, pages_id) = new_doc();
    let img = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 200, "Height" => 200,
            "ColorSpace" => "DeviceGray", "BitsPerComponent" => 8 },
        vec![0x80; 200 * 200],
    ));
    let cid = doc.add_object(Stream::new(dictionary! {}, b"q 200 0 0 200 72 570 cm /Im1 Do Q".to_vec()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => img } },
        "Contents" => cid,
    });
    finish(doc, pages_id, vec![page], None, None).save(dir.join("scan-1p.pdf")).unwrap();

    // Same text, but with /Rotate 90, or a MediaBox that does not start at the origin.
    let tweak = |f: &dyn Fn(&mut lopdf::Dictionary)| {
        let mut d = text_doc(&[(595.0, 842.0, "Halo Dunia halaman 1")], title, false);
        for o in d.objects.values_mut() {
            if let Object::Dictionary(dict) = o {
                if dict.get(b"Type").ok().and_then(|t| t.as_name().ok()) == Some(b"Page".as_slice()) {
                    f(dict);
                }
            }
        }
        d
    };
    tweak(&|p| p.set("Rotate", 90)).save(dir.join("rotated-90.pdf")).unwrap();
    let mut d = tweak(&|p| p.set("MediaBox", vec![100.into(), 100.into(), 695.into(), 942.into()]));
    for o in d.objects.values_mut() {
        if let Object::Stream(st) = o {
            // Text shifted by the box origin: still 72pt from left, 82pt from top of the visible page.
            st.set_plain_content(b"BT /F1 24 Tf 172 860 Td (Halo Dunia halaman 1) Tj ET".to_vec());
        }
    }
    d.save(dir.join("offset-box.pdf")).unwrap();

    encrypt_to(text_doc(&HELLO, title, false), &dir.join("encrypted.pdf"), "rahasia", "rahasia");
    encrypt_to(text_doc(&HELLO, title, false), &dir.join("owner-only.pdf"), "", "pemilik");

    let bytes = std::fs::read(dir.join("hello-3p.pdf")).unwrap();
    std::fs::write(dir.join("corrupt.pdf"), &bytes[..200]).unwrap();
    std::fs::write(dir.join("not-pdf.txt"), "bukan pdf").unwrap();
    write_annotated_pdf(&dir.join("annotated.pdf"));
    write_two_lines_pdf(&dir.join("two-lines.pdf"));
}
