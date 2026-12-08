//! Form fields on the page: which field a click hits, what the click does, and the text field being edited.
use pdf_core::{DocId, EditOp, FieldInfo, FieldKind, FieldValue};
use std::collections::{HashMap, VecDeque};

/// Index in `fields` of the topmost (last) field on `page` whose box, grown by 2 pt, holds `pt`.
/// Kinds the app cannot fill (push buttons, signature fields) are skipped, so clicks there reach what is below.
pub fn field_at(fields: &[FieldInfo], page: u16, pt: (f32, f32)) -> Option<usize> {
    const TOL: f32 = 2.0;
    fields.iter().rposition(|f| {
        let r = f.rect;
        f.kind != FieldKind::Other && f.page == page && pt.0 >= r.x - TOL && pt.0 <= r.x + r.w + TOL && pt.1 >= r.y - TOL && pt.1 <= r.y + r.h + TOL
    })
}

/// Whether a page click with `tool` opens the field under it: Select, and Fill & Sign unless a signature is armed
/// (then the click places the signature, also on a field).
pub fn opens_fields(tool: &str, sign_armed: bool) -> bool {
    tool == "select" || (tool == "sign" && !sign_armed)
}

/// A text field open for typing: `field` indexes the document's field list.
pub struct Editing {
    pub field: usize,
    pub original: String,
    pub text: String,
}

/// The edit is left (Enter, a click elsewhere, another field): the value to commit, if the text changed.
/// Escape drops the `Editing` instead, so nothing is committed.
pub fn on_switch(editing: Option<Editing>) -> Option<FieldValue> {
    editing.filter(|e| e.text != e.original).map(|e| FieldValue::Text(e.text))
}

/// What a click on a field does.
pub enum Click {
    ReadOnly,
    /// Open the text editor over the field.
    Type,
    /// Show the options under the field.
    Choose,
    /// Set this value right away (checkbox, radio).
    Set(FieldValue),
    /// Nothing to do: kinds the app cannot fill (push buttons, signature fields), or a radio already on.
    Ignore,
}

pub fn click(f: &FieldInfo) -> Click {
    match f.kind {
        _ if f.read_only => Click::ReadOnly,
        FieldKind::Text { .. } => Click::Type,
        FieldKind::Combo | FieldKind::List => Click::Choose,
        FieldKind::Checkbox => Click::Set(FieldValue::Checked(!f.checked)),
        FieldKind::Radio if f.checked => Click::Ignore,
        FieldKind::Radio => Click::Set(FieldValue::Checked(true)),
        FieldKind::Other => Click::Ignore,
    }
}

/// A row of the Form panel: a "Page N" header or one field.
pub struct PanelRow {
    pub header: bool,
    pub page: u16,
    pub index: u32,
    pub icon: &'static str,
    pub label: String,
    pub value: String,
    pub locked: bool,
}

/// Form panel rows: fields (already in page order) grouped under a header per page.
pub fn panel_rows(fields: &[FieldInfo]) -> Vec<PanelRow> {
    let mut rows = Vec::new();
    let mut last = None;
    for f in fields {
        if last != Some(f.page) {
            last = Some(f.page);
            rows.push(PanelRow { header: true, page: f.page, index: 0, icon: "", label: String::new(), value: String::new(), locked: false });
        }
        let (icon, value) = match f.kind {
            FieldKind::Text { .. } => ("type", f.value.clone()),
            FieldKind::Checkbox => ("square", if f.checked { "✓".into() } else { String::new() }),
            FieldKind::Radio => ("circle", if f.checked { "✓".into() } else { String::new() }),
            FieldKind::Combo | FieldKind::List => ("chevron-down", f.value.clone()),
            FieldKind::Other => ("text-cursor-input", String::new()),
        };
        let mut label = if f.label.is_empty() { f.name.clone() } else { f.label.clone() };
        if f.kind == FieldKind::Radio && !f.export.is_empty() {
            label = format!("{label}: {}", f.export);
        }
        rows.push(PanelRow { header: false, page: f.page, index: f.index, icon, label, value, locked: f.read_only });
    }
    rows
}

/// What clicking a Form panel row does: always jump to the field; only text and choice fields also open an editor.
/// Checkboxes and radios are never changed from the panel (looking is not changing).
pub fn row_opens_editor(f: &FieldInfo) -> bool {
    !f.read_only && matches!(f.kind, FieldKind::Text { .. } | FieldKind::Combo | FieldKind::List)
}

/// Whether "Clear form" would change something (the same test `EditOp::ClearForm` applies).
pub fn can_clear(fields: &[FieldInfo]) -> bool {
    fields.iter().any(|f| !f.read_only && f.kind != FieldKind::Other && (f.checked || !f.value.is_empty()))
}

/// Field edits waiting per document while another edit of it is in flight, sent one per `Edited`, in order.
#[derive(Default)]
pub struct FieldQueue(HashMap<DocId, VecDeque<EditOp>>);

impl FieldQueue {
    /// `busy`: an edit of `doc` is in flight. Returns the op to send now, or None when it was queued.
    pub fn push(&mut self, doc: DocId, op: EditOp, busy: bool) -> Option<EditOp> {
        let q = self.0.entry(doc).or_default();
        if !busy && q.is_empty() {
            return Some(op);
        }
        q.push_back(op);
        None
    }

    /// An edit of `doc` was answered: the next queued op to send, if any.
    pub fn next(&mut self, doc: DocId) -> Option<EditOp> {
        self.0.get_mut(&doc)?.pop_front()
    }

    /// Ops of `doc` still wait here (not yet sent to the worker).
    pub fn waiting(&self, doc: DocId) -> bool {
        self.0.get(&doc).is_some_and(|q| !q.is_empty())
    }

    /// The document was closed: its queued ops are dropped.
    pub fn clear(&mut self, doc: DocId) {
        self.0.remove(&doc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_core::RectPt;

    fn field(page: u16, x: f32, y: f32, w: f32, h: f32, kind: FieldKind) -> FieldInfo {
        FieldInfo {
            page,
            index: 0,
            name: "f".into(),
            label: "f".into(),
            kind,
            rect: RectPt { x, y, w, h },
            value: String::new(),
            export: String::new(),
            checked: false,
            options: Vec::new(),
            read_only: false,
        }
    }

    #[test]
    fn field_at_edges_overlap_and_other_page() {
        let t = FieldKind::Text { multiline: false };
        let f = [field(0, 10.0, 10.0, 50.0, 20.0, t), field(0, 40.0, 20.0, 50.0, 20.0, t), field(1, 0.0, 0.0, 99.0, 99.0, t)];
        assert_eq!(field_at(&f, 0, (45.0, 25.0)), Some(1)); // overlap: the topmost
        assert_eq!(field_at(&f, 0, (15.0, 15.0)), Some(0));
        assert_eq!(field_at(&f, 0, (8.5, 15.0)), Some(0)); // 1.5 pt outside the left edge
        assert_eq!(field_at(&f, 0, (61.9, 11.0)), Some(0)); // 1.9 pt outside the right edge
        assert_eq!(field_at(&f, 0, (7.0, 15.0)), None); // 3 pt outside
        assert_eq!(field_at(&f, 0, (15.0, 31.5)), Some(0)); // 1.5 pt below field 0, left of field 1
        assert_eq!(field_at(&f, 0, (15.0, 33.0)), None);
        assert_eq!(field_at(&f, 2, (15.0, 15.0)), None); // no field on that page
        assert_eq!(field_at(&f, 1, (15.0, 15.0)), Some(2));
    }

    #[test]
    fn field_at_skips_fields_the_app_cannot_fill() {
        let t = FieldKind::Text { multiline: false };
        let f = [field(0, 0.0, 0.0, 99.0, 99.0, t), field(0, 10.0, 10.0, 50.0, 20.0, FieldKind::Other)];
        assert_eq!(field_at(&f, 0, (15.0, 15.0)), Some(0)); // the /Sig box on top is passed through
        assert_eq!(field_at(&f[1..], 0, (15.0, 15.0)), None);
    }

    #[test]
    fn armed_signature_wins_over_fields() {
        assert!(opens_fields("select", false));
        assert!(opens_fields("select", true)); // armed only matters for Fill & Sign
        assert!(opens_fields("sign", false));
        assert!(!opens_fields("sign", true));
        assert!(!opens_fields("comment", false));
    }

    #[test]
    fn commit_on_switch_and_cancel_on_escape() {
        let open = |text: &str| Some(Editing { field: 3, original: "Ana".into(), text: text.into() });
        assert!(matches!(on_switch(open("Budi")), Some(FieldValue::Text(t)) if t == "Budi"));
        assert!(on_switch(open("Ana")).is_none()); // unchanged: no edit
        assert!(matches!(on_switch(open("")), Some(FieldValue::Text(t)) if t.is_empty())); // cleared is a change
        assert!(on_switch(None).is_none());
        // Escape: the editing state is dropped, so a later switch has nothing to commit
        let mut editing = open("Budi");
        drop(editing.take());
        assert!(on_switch(editing).is_none());
    }

    #[test]
    fn panel_rows_group_by_page_and_show_values() {
        let mut a = field(0, 0.0, 0.0, 9.0, 9.0, FieldKind::Checkbox);
        a.checked = true;
        let mut b = field(0, 0.0, 0.0, 9.0, 9.0, FieldKind::Text { multiline: false });
        b.index = 1;
        b.value = "Budi".into();
        b.read_only = true;
        let mut c = field(1, 0.0, 0.0, 9.0, 9.0, FieldKind::Combo);
        c.label = String::new();
        c.name = "country".into();
        let mut d = field(1, 0.0, 0.0, 9.0, 9.0, FieldKind::Radio);
        d.name = "size".into();
        d.label = "size".into();
        d.export = "M".into();
        let f = [a, b, c, d];
        let rows = panel_rows(&f);
        let shape: Vec<_> = rows.iter().map(|r| (r.header, r.page, r.label.as_str(), r.value.as_str(), r.locked)).collect();
        assert_eq!(
            shape,
            [(true, 0, "", "", false), (false, 0, "f", "✓", false), (false, 0, "f", "Budi", true), (true, 1, "", "", false), (false, 1, "country", "", false), (false, 1, "size: M", "", false)]
        );
        assert!(panel_rows(&[]).is_empty());
    }

    #[test]
    fn panel_click_never_opens_checkbox_or_radio() {
        let mut f = field(0, 0.0, 0.0, 9.0, 9.0, FieldKind::Checkbox);
        assert!(!row_opens_editor(&f));
        f.kind = FieldKind::Radio;
        assert!(!row_opens_editor(&f));
        f.kind = FieldKind::Other;
        assert!(!row_opens_editor(&f));
        for k in [FieldKind::Text { multiline: false }, FieldKind::Combo, FieldKind::List] {
            f.kind = k;
            assert!(row_opens_editor(&f));
        }
        f.read_only = true; // jump only; no "read-only" toast just for looking
        assert!(!row_opens_editor(&f));
    }

    #[test]
    fn can_clear_needs_an_editable_filled_field() {
        let mut f = field(0, 0.0, 0.0, 9.0, 9.0, FieldKind::Text { multiline: false });
        assert!(!can_clear(&[f.clone()])); // empty
        f.value = "x".into();
        assert!(can_clear(&[f.clone()]));
        f.read_only = true;
        assert!(!can_clear(&[f.clone()])); // locked
        f.read_only = false;
        f.kind = FieldKind::Other;
        assert!(!can_clear(&[f]));
    }

    #[test]
    fn click_by_kind() {
        let mut f = field(0, 0.0, 0.0, 9.0, 9.0, FieldKind::Checkbox);
        assert!(matches!(click(&f), Click::Set(FieldValue::Checked(true))));
        f.checked = true;
        assert!(matches!(click(&f), Click::Set(FieldValue::Checked(false))));
        f.kind = FieldKind::Radio;
        assert!(matches!(click(&f), Click::Ignore)); // already on: no edit
        f.checked = false;
        assert!(matches!(click(&f), Click::Set(FieldValue::Checked(true))));
        f.kind = FieldKind::Text { multiline: true };
        assert!(matches!(click(&f), Click::Type));
        f.kind = FieldKind::Combo;
        assert!(matches!(click(&f), Click::Choose));
        f.kind = FieldKind::List;
        assert!(matches!(click(&f), Click::Choose));
        f.kind = FieldKind::Other;
        assert!(matches!(click(&f), Click::Ignore));
        f.read_only = true;
        f.kind = FieldKind::Checkbox;
        assert!(matches!(click(&f), Click::ReadOnly));
    }

    #[test]
    fn field_queue_waits_for_edited_in_order() {
        let op = |t: &str| EditOp::SetField { page: 0, index: 1, name: "f".into(), export: String::new(), value: FieldValue::Text(t.into()) };
        let text = |o: Option<EditOp>| match o {
            Some(EditOp::SetField { value: FieldValue::Text(t), .. }) => Some(t),
            _ => None,
        };
        let (a, b) = (DocId(1), DocId(2));
        let mut q = FieldQueue::default();
        assert_eq!(text(q.push(a, op("1"), false)).as_deref(), Some("1")); // idle: send now
        assert!(!q.waiting(a));
        assert!(q.push(a, op("2"), true).is_none()); // busy: queued
        assert!(q.waiting(a) && !q.waiting(b)); // Save of `a` must wait
        assert!(q.push(a, op("3"), false).is_none()); // queue not empty: stays behind "2"
        assert_eq!(text(q.push(b, op("x"), false)).as_deref(), Some("x")); // other documents are independent
        assert_eq!(text(q.next(a)).as_deref(), Some("2"));
        assert_eq!(text(q.next(a)).as_deref(), Some("3"));
        assert!(!q.waiting(a));
        assert!(q.next(a).is_none());
        assert!(q.push(a, op("4"), true).is_none());
        q.clear(a);
        assert!(q.next(a).is_none());
    }
}
