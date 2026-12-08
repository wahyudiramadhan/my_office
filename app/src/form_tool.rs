//! Form fields on the page: which field a click hits, what the click does, and the text field being edited.
use pdf_core::{DocId, EditOp, FieldInfo, FieldKind, FieldValue};
use std::collections::{HashMap, VecDeque};

/// Index in `fields` of the topmost (last) field on `page` whose box, grown by 2 pt, holds `pt`.
pub fn field_at(fields: &[FieldInfo], page: u16, pt: (f32, f32)) -> Option<usize> {
    const TOL: f32 = 2.0;
    fields.iter().rposition(|f| {
        let r = f.rect;
        f.page == page && pt.0 >= r.x - TOL && pt.0 <= r.x + r.w + TOL && pt.1 >= r.y - TOL && pt.1 <= r.y + r.h + TOL
    })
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
        let op = |t: &str| EditOp::SetField { page: 0, index: 1, value: FieldValue::Text(t.into()) };
        let text = |o: Option<EditOp>| match o {
            Some(EditOp::SetField { value: FieldValue::Text(t), .. }) => Some(t),
            _ => None,
        };
        let (a, b) = (DocId(1), DocId(2));
        let mut q = FieldQueue::default();
        assert_eq!(text(q.push(a, op("1"), false)).as_deref(), Some("1")); // idle: send now
        assert!(q.push(a, op("2"), true).is_none()); // busy: queued
        assert!(q.push(a, op("3"), false).is_none()); // queue not empty: stays behind "2"
        assert_eq!(text(q.push(b, op("x"), false)).as_deref(), Some("x")); // other documents are independent
        assert_eq!(text(q.next(a)).as_deref(), Some("2"));
        assert_eq!(text(q.next(a)).as_deref(), Some("3"));
        assert!(q.next(a).is_none());
        assert!(q.push(a, op("4"), true).is_none());
        q.clear(a);
        assert!(q.next(a).is_none());
    }
}
