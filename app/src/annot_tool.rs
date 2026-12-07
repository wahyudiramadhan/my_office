//! Annotation tools: colours, stamps and the geometry behind Comment, Highlight, Pen, Draw and Stamp.
use pdf_core::{AnnotInfo, AnnotKind, DocId, RectPt, Rgb};

/// Yellow, green, blue, pink, red — the same order as the swatches in annotpop.slint.
pub const COLORS: [Rgb; 5] = [[0xFF, 0xD6, 0x0A], [0x34, 0xC7, 0x59], [0x2F, 0x80, 0xED], [0xFF, 0x6F, 0xB5], [0xE5, 0x48, 0x4D]];

/// Stamp labels and colours, in the order of the Stamp popover.
pub const STAMPS: [(&str, Rgb); 5] = [
    ("Approved", COLORS[1]),
    ("Draft", COLORS[2]),
    ("Confidential", COLORS[4]),
    ("Final", COLORS[1]),
    ("Not approved", COLORS[4]),
];

/// A drag with Highlight, Pen or Draw on one page: page-local px (for the preview) and page pt (for the annotation).
pub struct Stroke {
    pub doc: DocId,
    pub page: u16,
    pub px: Vec<(f32, f32)>,
    pub pt: Vec<(f32, f32)>,
}

/// What the annotation text editor is open for: a note at a point or a text box.
pub enum Pending {
    Note((f32, f32)),
    FreeText(RectPt),
    /// New text for the annotation at this /Annots index.
    Edit(u32),
}

/// A row of the Comments panel: a "Page N" header, or one annotation.
pub struct Row {
    pub header: bool,
    pub page: u16,
    pub index: u32,
    pub kind: AnnotKind,
    pub text: String,
    pub author: String,
    pub when: String,
    pub selected: bool,
    pub editable: bool,
}

/// Comments panel rows: the annotations by page, each page led by a header; `selected` is (page, index).
pub fn rows(annots: &[AnnotInfo], selected: Option<(u16, u32)>) -> Vec<Row> {
    let mut sorted: Vec<&AnnotInfo> = annots.iter().collect();
    sorted.sort_by_key(|a| a.page); // stable: /Annots order within a page
    let mut out = Vec::new();
    for a in sorted {
        if out.last().is_none_or(|r: &Row| r.page != a.page) {
            out.push(Row {
                header: true,
                page: a.page,
                index: 0,
                kind: AnnotKind::Other,
                text: String::new(),
                author: String::new(),
                when: String::new(),
                selected: false,
                editable: false,
            });
        }
        out.push(Row {
            header: false,
            page: a.page,
            index: a.index,
            kind: a.kind,
            text: a.contents.clone(),
            author: a.author.clone(),
            when: pdf_date_label(&a.date),
            selected: selected == Some((a.page, a.index)),
            editable: matches!(a.kind, AnnotKind::Note | AnnotKind::FreeText),
        });
    }
    out
}

/// SVG path commands for the preview, offset by `off`: the polyline through `px`, or (`rect`) the box from its first to last point.
pub fn preview_path(px: &[(f32, f32)], off: (f32, f32), rect: bool) -> String {
    let (Some(&a), Some(&b)) = (px.first(), px.last()) else { return String::new() };
    let pts = if rect { vec![a, (b.0, a.1), b, (a.0, b.1), a] } else { px.to_vec() };
    let mut out = String::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        out += &format!("{}{} {} ", if i == 0 { "M" } else { "L" }, x + off.0, y + off.1);
    }
    out.trim_end().to_string()
}

/// The rectangle spanned by a drag from `a` to `b`, with a positive width and height.
pub fn drag_rect(a: (f32, f32), b: (f32, f32)) -> RectPt {
    RectPt { x: a.0.min(b.0), y: a.1.min(b.1), w: (a.0 - b.0).abs(), h: (a.1 - b.1).abs() }
}

/// First and last points always kept; a point closer than `min_step` to the last kept one is dropped.
pub fn thin_points(points: &[(f32, f32)], min_step: f32) -> Vec<(f32, f32)> {
    let mut out: Vec<(f32, f32)> = Vec::with_capacity(points.len());
    for (i, &p) in points.iter().enumerate() {
        let far = |q: &(f32, f32)| (p.0 - q.0).hypot(p.1 - q.1) >= min_step;
        if out.last().is_none_or(far) || i + 1 == points.len() {
            out.push(p);
        }
    }
    out
}

/// Index in `annots` of the topmost (last) annotation on `page` whose box, grown by 3 pt, holds `p`.
pub fn annot_at(annots: &[AnnotInfo], page: u16, p: (f32, f32)) -> Option<usize> {
    const TOL: f32 = 3.0;
    annots.iter().rposition(|a| {
        let r = a.rect;
        a.page == page && p.0 >= r.x - TOL && p.0 <= r.x + r.w + TOL && p.1 >= r.y - TOL && p.1 <= r.y + r.h + TOL
    })
}

/// `"D:20261207140300+07'00'"` → `"2026-12-07 14:03"`; anything else → `""`.
pub fn pdf_date_label(raw: &str) -> String {
    let d = raw.strip_prefix("D:").unwrap_or(raw).as_bytes();
    if d.len() < 12 || !d[..12].iter().all(u8::is_ascii_digit) {
        return String::new();
    }
    let f = |a: usize, b: usize| std::str::from_utf8(&d[a..b]).unwrap_or_default();
    format!("{}-{}-{} {}:{}", f(0, 4), f(4, 6), f(6, 8), f(8, 10), f(10, 12))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_group_by_page_and_mark_selection() {
        let mk = |page, index, kind, text: &str| AnnotInfo {
            page,
            index,
            kind,
            contents: text.into(),
            author: "Ana".into(),
            date: "D:20261207140300Z".into(),
            ..annot(page, 0.0, 0.0, 1.0, 1.0)
        };
        let a = [mk(0, 0, AnnotKind::Note, "a"), mk(0, 1, AnnotKind::Highlight, "b"), mk(2, 5, AnnotKind::Note, "c")];
        let r = rows(&a, Some((2, 5)));
        let shape: Vec<_> = r.iter().map(|r| (r.header, r.page, r.text.as_str())).collect();
        assert_eq!(shape, [(true, 0, ""), (false, 0, "a"), (false, 0, "b"), (true, 2, ""), (false, 2, "c")]);
        assert_eq!(r.iter().filter(|r| r.selected).map(|r| (r.page, r.index)).collect::<Vec<_>>(), [(2, 5)]);
        assert!(r[1].editable && !r[2].editable);
        assert_eq!((r[1].author.as_str(), r[1].when.as_str()), ("Ana", "2026-12-07 14:03"));
        assert_eq!(r[2].kind, AnnotKind::Highlight);
    }

    fn annot(page: u16, x: f32, y: f32, w: f32, h: f32) -> AnnotInfo {
        AnnotInfo {
            page,
            index: 0,
            kind: AnnotKind::Square,
            rect: RectPt { x, y, w, h },
            contents: String::new(),
            author: String::new(),
            date: String::new(),
            color: None,
        }
    }

    #[test]
    fn drag_rect_normalizes() {
        assert_eq!(drag_rect((10.0, 20.0), (5.0, 8.0)), RectPt { x: 5.0, y: 8.0, w: 5.0, h: 12.0 });
    }

    #[test]
    fn thin_points_keeps_ends_and_drops_close() {
        let pts = [(0.0, 0.0), (0.2, 0.0), (2.0, 0.0), (2.1, 0.0)];
        assert_eq!(thin_points(&pts, 1.0), vec![(0.0, 0.0), (2.0, 0.0), (2.1, 0.0)]);
        assert_eq!(thin_points(&[(1.0, 1.0)], 1.0), vec![(1.0, 1.0)]);
        assert!(thin_points(&[], 1.0).is_empty());
    }

    #[test]
    fn annot_at_prefers_topmost_and_tolerance() {
        let a = [annot(0, 10.0, 10.0, 50.0, 50.0), annot(0, 30.0, 30.0, 50.0, 50.0)];
        assert_eq!(annot_at(&a, 0, (40.0, 40.0)), Some(1));
        assert_eq!(annot_at(&a, 0, (15.0, 15.0)), Some(0));
        assert_eq!(annot_at(&a, 0, (8.0, 20.0)), Some(0)); // 2 pt outside
        assert_eq!(annot_at(&a, 0, (5.0, 20.0)), None); // 5 pt outside
        assert_eq!(annot_at(&a, 1, (40.0, 40.0)), None);
    }

    #[test]
    fn pdf_date_label_formats() {
        assert_eq!(pdf_date_label("D:20261207140300+07'00'"), "2026-12-07 14:03");
        assert_eq!(pdf_date_label("D:2026"), "");
        assert_eq!(pdf_date_label(""), "");
    }

    #[test]
    fn preview_path_offsets_and_boxes() {
        assert_eq!(preview_path(&[(1.0, 2.0), (3.0, 4.0)], (10.0, 20.0), false), "M11 22 L13 24");
        assert_eq!(preview_path(&[(0.0, 0.0), (5.0, 1.0), (2.0, 3.0)], (0.0, 0.0), true), "M0 0 L2 0 L2 3 L0 3 L0 0");
        assert_eq!(preview_path(&[], (0.0, 0.0), true), "");
    }

    #[test]
    fn palette_order() {
        assert_eq!(COLORS[0], [0xFF, 0xD6, 0x0A]);
        assert_eq!(COLORS[4], [0xE5, 0x48, 0x4D]);
        assert_eq!(STAMPS[0], ("Approved", COLORS[1]));
    }
}
