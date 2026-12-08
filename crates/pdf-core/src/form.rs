//! Form fields: listing, and the edit ops behind `EditOp::{SetField, ClearForm}`.
//! Values are written with lopdf, not PDFium's setters (those leave a stale /AP and write button states as strings;
//! see "Temuan uji coba" in the fill & sign spec). PDFium then writes the new /AP when the page is rendered.
use crate::{
    engine::pdfium,
    store::{lock, pdf_err},
    text::rect_pt,
    CoreError, DocId, DocStore, EditOp, RectPt,
};
use lopdf::{Document, LoadOptions, Object, ObjectId};
use pdfium_render::prelude::*;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text { multiline: bool },
    Checkbox,
    Radio,
    Combo,
    List,
    Other,
}

/// One widget of a form field (a radio group lists one per button).
#[derive(Clone, Debug, PartialEq)]
pub struct FieldInfo {
    pub page: u16,
    /// Index of the widget in the page's /Annots (as `AnnotInfo.index`).
    pub index: u32,
    pub name: String,
    /// /TU when present, else `name`.
    pub label: String,
    pub kind: FieldKind,
    pub rect: RectPt,
    pub value: String,
    /// A radio button's on-state name ("M" for button M of group `size`); empty for other kinds.
    pub export: String,
    pub checked: bool,
    pub options: Vec<String>,
    pub read_only: bool,
}

pub enum FieldValue {
    Text(String),
    /// Checkbox, or radio button (`true` selects that button).
    Checked(bool),
    /// Combo/list: one of the field's options.
    Choice(String),
}

fn err(e: PdfiumError) -> CoreError {
    CoreError::Corrupt(e.to_string())
}

fn invalid(m: &str) -> CoreError {
    CoreError::InvalidEdit(m.into())
}

/// Every widget of `doc`, by page then index; label = name. Caller holds `lock()`.
fn list(doc: &PdfDocument) -> Result<Vec<FieldInfo>, CoreError> {
    let mut out = vec![];
    let mut names: Option<std::collections::HashMap<(u16, u32), String>> = None;
    for (pi, p) in doc.pages().iter().enumerate() {
        for (i, a) in p.annotations().iter().enumerate() {
            let Some(f) = a.as_form_field() else { continue };
            let opts = |o: &PdfFormFieldOptions| {
                o.iter()
                    .filter_map(|o| o.label().cloned())
                    .collect::<Vec<_>>()
            };
            // pdfium-render's is_checked misreads /AS (checkbox: only "Yes" counts; radio: /V Off == /AS Off counts as
            // checked), so a button is on when its /AS names a state other than Off.
            let on = |c: Result<bool, PdfiumError>| {
                f.appearance_stream()
                    .map_or(c.unwrap_or(false), |s| s != "Off")
            };
            let (kind, value, checked, options) = if let Some(t) = f.as_text_field() {
                (
                    FieldKind::Text {
                        multiline: t.is_multiline(),
                    },
                    t.value(),
                    false,
                    vec![],
                )
            } else if let Some(c) = f.as_checkbox_field() {
                (FieldKind::Checkbox, None, on(c.is_checked()), vec![])
            } else if let Some(r) = f.as_radio_button_field() {
                (FieldKind::Radio, None, on(r.is_checked()), vec![])
            } else if let Some(c) = f.as_combo_box_field() {
                (FieldKind::Combo, c.value(), false, opts(c.options()))
            } else if let Some(l) = f.as_list_box_field() {
                (FieldKind::List, l.value(), false, opts(l.options()))
            } else {
                (FieldKind::Other, None, false, vec![])
            };
            let name = f.name().unwrap_or_default();
            let mut export = String::new();
            if f.as_radio_button_field().is_some() {
                if names.is_none() {
                    // PDFium has no public export-name getter: read the /AP /N keys from a re-save, once per listing
                    names = Some(radio_names(doc));
                }
                export = names.as_ref().and_then(|n| n.get(&(pi as u16, i as u32))).cloned().unwrap_or_default();
            }
            out.push(FieldInfo {
                page: pi as u16,
                index: i as u32,
                label: name.clone(),
                name,
                kind,
                rect: rect_pt(&p, a.bounds().map_err(err)?)?,
                value: value.unwrap_or_default(),
                export,
                checked,
                options,
                read_only: f.is_read_only(),
            });
        }
    }
    Ok(out)
}

/// On-state name of each radio button widget, by (page, /Annots index).
fn radio_names(doc: &PdfDocument) -> std::collections::HashMap<(u16, u32), String> {
    let mut out = std::collections::HashMap::new();
    let Ok(d) = doc.save_to_bytes().map_err(|_| ()).and_then(|b| load(&b, None, false).map_err(|_| ())) else { return out };
    for (pi, page) in annots(&d).iter().enumerate() {
        for (i, w) in page.iter().enumerate() {
            let Some(w) = w else { continue };
            if let [n] = on_states(&d, *w).as_slice() {
                out.insert((pi as u16, i as u32), String::from_utf8_lossy(n).into_owned());
            }
        }
    }
    out
}

/// `strict`: fail instead of skipping malformed objects or rebuilding the xref (needed before rewriting the file).
fn load(bytes: &[u8], pw: Option<&str>, strict: bool) -> Result<Document, lopdf::Error> {
    Document::load_mem_with_options(
        bytes,
        LoadOptions {
            strict,
            ..LoadOptions::with_password(pw.unwrap_or(""))
        },
    )
}

/// Object id of every /Annots entry, by page then index (`None`: a direct dictionary).
fn annots(d: &Document) -> Vec<Vec<Option<ObjectId>>> {
    d.get_pages()
        .values()
        .map(|&p| {
            let a = d
                .get_dictionary(p)
                .and_then(|p| p.get_deref(b"Annots", d))
                .and_then(Object::as_array);
            a.map(|a| a.iter().map(|o| o.as_reference().ok()).collect())
                .unwrap_or_default()
        })
        .collect()
}

/// The field owning widget `w`: `w` itself if it has /T, else the nearest /Parent that has one.
fn field_of(d: &Document, mut w: ObjectId) -> Option<ObjectId> {
    for _ in 0..32 {
        let dict = d.get_dictionary(w).ok()?;
        if dict.has(b"T") {
            return Some(w);
        }
        w = dict.get(b"Parent").and_then(Object::as_reference).ok()?;
    }
    None
}

/// Widgets of terminal field `f`: its /Kids, or itself when it has none.
fn widgets_of(d: &Document, f: ObjectId) -> Vec<ObjectId> {
    match d
        .get_dictionary(f)
        .and_then(|f| f.get(b"Kids"))
        .and_then(Object::as_array)
    {
        Ok(k) => k.iter().filter_map(|o| o.as_reference().ok()).collect(),
        Err(_) => vec![f],
    }
}

/// Appearance state names of widget `w` other than /Off.
fn on_states(d: &Document, w: ObjectId) -> Vec<Vec<u8>> {
    let n = d
        .get_dictionary(w)
        .and_then(|w| w.get_deref(b"AP", d))
        .and_then(Object::as_dict)
        .and_then(|ap| ap.get_deref(b"N", d));
    n.and_then(Object::as_dict)
        .map(|n| {
            n.iter()
                .map(|(k, _)| k.clone())
                .filter(|k| k != b"Off")
                .collect()
        })
        .unwrap_or_default()
}

/// Writes `value` (`None` = clear) into the field of widget `w`; returns the field's widgets.
fn write(
    d: &mut Document,
    w: ObjectId,
    kind: FieldKind,
    value: Option<&FieldValue>,
) -> Result<Vec<ObjectId>, CoreError> {
    use FieldKind as K;
    let f = field_of(d, w).ok_or_else(|| invalid("not a form field"))?;
    let kids = widgets_of(d, f);
    fn dict(d: &mut Document, id: ObjectId) -> Result<&mut lopdf::Dictionary, CoreError> {
        d.get_dictionary_mut(id)
            .map_err(|e| CoreError::Corrupt(e.to_string()))
    }
    match (kind, value) {
        (K::Text { .. }, Some(FieldValue::Text(_)) | None)
        | (K::Combo | K::List, Some(FieldValue::Choice(_)) | None) => {
            let fd = dict(d, f)?;
            match value {
                Some(FieldValue::Text(s) | FieldValue::Choice(s)) => {
                    fd.set("V", lopdf::text_string(s))
                }
                _ => {
                    fd.remove(b"V");
                }
            }
            fd.remove(b"I"); // stale list selection indices
                             // No /AP: PDFium generates one with the new value on the next render.
            for k in &kids {
                dict(d, *k)?.remove(b"AP");
            }
        }
        (K::Checkbox | K::Radio, Some(FieldValue::Checked(_)) | None) => {
            let on = matches!(value, Some(FieldValue::Checked(true)));
            // shortcut: a button without an on appearance gets "Yes" and draws nothing; generate an AP if such files show up
            let state = if on {
                on_states(d, w)
                    .into_iter()
                    .next()
                    .unwrap_or(b"Yes".to_vec())
            } else {
                b"Off".to_vec()
            };
            // Other buttons with the same on-state turn on too only for checkboxes and RadiosInUnison (Ff bit 26).
            let ff = d
                .get_dictionary(f)
                .and_then(|f| f.get(b"Ff"))
                .and_then(Object::as_i64)
                .unwrap_or(0);
            let unison = kind == K::Checkbox || ff & (1 << 25) != 0;
            let per_kid: Vec<_> = kids
                .iter()
                .map(|&k| {
                    (
                        k,
                        on && (k == w || unison && on_states(d, k).contains(&state)),
                    )
                })
                .collect();
            dict(d, f)?.set("V", Object::Name(state.clone()));
            for (k, sel) in per_kid {
                dict(d, k)?.set(
                    "AS",
                    Object::Name(if sel { state.clone() } else { b"Off".to_vec() }),
                );
            }
        }
        (K::Other, _) => return Err(invalid("unsupported field")),
        _ => return Err(invalid("value does not match the field kind")),
    }
    Ok(kids)
}

/// Runs a form op (caller holds `lock()`): edits PDFium's re-save of `doc` with lopdf, reloads `doc` from the result, and renders every
/// page holding a changed widget so PDFium writes its /AP. Never sets /NeedAppearances (PDFium would then replace the
/// file's own checkbox/radio appearances).
pub(crate) fn apply(doc: &mut PdfDocument, op: EditOp, pw: Option<&str>) -> Result<(), CoreError> {
    // The whole file is rewritten from `d`, and a lenient lopdf load silently drops what it cannot parse. So load
    // PDFium's own re-save (normalised xref, so files with bad offsets still work) strictly, and refuse on failure.
    // The stored bytes are the original file until the first edit, so they are not guaranteed to be PDFium-written.
    let saved = doc.save_to_bytes().map_err(err)?;
    let mut d = load(&saved, pw, true).map_err(|_| {
        invalid("form editing is not supported for this file (it has damaged parts)")
    })?;
    // shortcut: lopdf saves decrypted, so encrypted files are refused; re-encrypt with the loaded state to support them
    if d.was_encrypted() {
        return Err(invalid(
            "form editing is not supported for password-protected files",
        ));
    }
    let fields = list(doc)?;
    let table = annots(&d);
    let widget = |f: &FieldInfo| {
        table
            .get(f.page as usize)
            .and_then(|v| v.get(f.index as usize))
            .copied()
            .flatten()
    };
    let mut touched = vec![];
    match op {
        EditOp::SetField {
            page,
            index,
            name,
            export,
            value,
        } => {
            let f = fields
                .iter()
                .find(|f| f.page == page && f.index == index)
                .ok_or_else(|| invalid("not a form field"))?;
            if f.name != name || f.export != export {
                return Err(invalid("the form changed, try again"));
            }
            if f.read_only {
                return Err(invalid("field is read-only"));
            }
            if let FieldValue::Choice(c) = &value {
                if !f.options.contains(c) {
                    return Err(invalid("not one of the field's options"));
                }
            }
            let w = widget(f).ok_or_else(|| invalid("not a form field"))?;
            touched = write(&mut d, w, f.kind, Some(&value))?;
        }
        EditOp::ClearForm => {
            if fields.is_empty() {
                return Err(invalid("no form fields"));
            }
            let set = |f: &&FieldInfo| {
                !f.read_only && f.kind != FieldKind::Other && (f.checked || !f.value.is_empty())
            };
            let targets: Vec<_> = fields.iter().filter(set).collect();
            if targets.is_empty() {
                return Err(invalid("nothing to clear"));
            }
            for f in targets {
                if let Some(w) = widget(f) {
                    touched.extend(write(&mut d, w, f.kind, None)?);
                }
            }
        }
        _ => unreachable!("not a form op"),
    }
    let pages: BTreeSet<u16> = table
        .iter()
        .enumerate()
        .filter(|(_, v)| v.iter().any(|w| w.is_some_and(|w| touched.contains(&w))))
        .map(|(p, _)| p as u16)
        .collect();
    let mut out = vec![];
    d.save_to(&mut out)
        .map_err(|e| CoreError::Corrupt(e.to_string()))?;
    *doc = pdfium()
        .load_pdf_from_byte_vec(out, pw)
        .map_err(pdf_err(pw))?;
    let cfg = PdfRenderConfig::new()
        .set_target_size(100, 100)
        .render_form_data(true)
        .render_annotations(true);
    for p in pages {
        doc.pages()
            .get(p)
            .map_err(err)?
            .render_with_config(&cfg)
            .map_err(err)?;
    }
    Ok(())
}

impl DocStore {
    /// Every form field widget, by page then index.
    pub fn fields(&self, id: DocId) -> Result<Vec<FieldInfo>, CoreError> {
        let e = self.docs.get(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        let _g = lock();
        let mut out = list(&e.doc)?;
        if out.is_empty() {
            return Ok(out); // no form: skip the whole-file lopdf parse
        }
        // /TU is not exposed by pdfium-render; read it with lopdf (labels fall back to names if that fails).
        if let Ok(d) = load(&e.bytes, e.password.as_deref(), false) {
            let table = annots(&d);
            for f in &mut out {
                let tu = table
                    .get(f.page as usize)
                    .and_then(|v| v.get(f.index as usize))
                    .copied()
                    .flatten()
                    .and_then(|w| field_of(&d, w));
                if let Some(Ok(s)) = tu
                    .and_then(|t| d.get_dictionary(t).ok()?.get(b"TU").ok())
                    .map(lopdf::decode_text_string)
                {
                    f.label = s;
                }
            }
        }
        Ok(out)
    }
}
