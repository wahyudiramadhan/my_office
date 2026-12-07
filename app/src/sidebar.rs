use crate::OutlineRow;
use pdf_core::OutlineItem;
use slint::{Model, VecModel};
use std::collections::HashSet;

/// Visible outline entries in display order with their index paths; children of a node show only
/// when its path is in `expanded`.
pub fn visible_outline<'a>(items: &'a [OutlineItem], expanded: &HashSet<Vec<usize>>) -> Vec<(Vec<usize>, &'a OutlineItem)> {
    fn walk<'a>(items: &'a [OutlineItem], path: &mut Vec<usize>, expanded: &HashSet<Vec<usize>>, out: &mut Vec<(Vec<usize>, &'a OutlineItem)>) {
        for (i, it) in items.iter().enumerate() {
            path.push(i);
            out.push((path.clone(), it));
            if expanded.contains(path) {
                walk(&it.children, path, expanded, out);
            }
            path.pop();
        }
    }
    let mut out = Vec::new();
    walk(items, &mut Vec::new(), expanded, &mut out);
    out
}

pub fn flatten_outline(items: &[OutlineItem], expanded: &HashSet<Vec<usize>>) -> Vec<OutlineRow> {
    visible_outline(items, expanded)
        .into_iter()
        .map(|(path, it)| OutlineRow {
            title: it.title.as_str().into(),
            page: it.page.map_or(-1, i32::from),
            depth: path.len() as i32 - 1,
            has_children: !it.children.is_empty(),
            expanded: !it.children.is_empty() && expanded.contains(&path),
        })
        .collect()
}

/// Expands or collapses outline row `row` of `model`, inserting/removing only its descendants so the
/// other rows (and the focused one) keep their elements.
pub fn toggle_row(items: &[OutlineItem], expanded: &mut HashSet<Vec<usize>>, model: &VecModel<OutlineRow>, row: usize) {
    let Some((path, _)) = visible_outline(items, expanded).into_iter().nth(row) else { return };
    if !expanded.remove(&path) {
        expanded.insert(path);
    }
    let rows = flatten_outline(items, expanded);
    let old = model.row_count();
    if rows.len() > old {
        for (j, r) in rows[row + 1..row + 1 + rows.len() - old].iter().enumerate() {
            model.insert(row + 1 + j, r.clone());
        }
    } else {
        for _ in 0..old - rows.len() {
            model.remove(row + 1);
        }
    }
    model.set_row_data(row, rows[row].clone());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str, page: Option<u16>, children: Vec<OutlineItem>) -> OutlineItem {
        OutlineItem { title: title.into(), page, children }
    }

    fn titles(rows: &[OutlineRow]) -> Vec<(String, i32, i32, bool, bool)> {
        rows.iter().map(|r| (r.title.to_string(), r.page, r.depth, r.has_children, r.expanded)).collect()
    }

    #[test]
    fn flatten_outline_hides_children_of_collapsed_nodes() {
        let items = vec![
            item("Bab 1", Some(0), vec![]),
            item("Bab 2", Some(1), vec![item("Bab 2.1", Some(2), vec![]), item("Lain", None, vec![])]),
        ];
        let s = |t: &str| t.to_string();
        assert_eq!(
            titles(&flatten_outline(&items, &HashSet::new())),
            [(s("Bab 1"), 0, 0, false, false), (s("Bab 2"), 1, 0, true, false)]
        );
        assert_eq!(
            titles(&flatten_outline(&items, &HashSet::from([vec![1]]))),
            [
                (s("Bab 1"), 0, 0, false, false),
                (s("Bab 2"), 1, 0, true, true),
                (s("Bab 2.1"), 2, 1, false, false),
                (s("Lain"), -1, 1, false, false),
            ]
        );
    }

    #[test]
    fn toggle_row_matches_flatten_after_expand_and_collapse() {
        let items = vec![
            item("A", Some(0), vec![item("A.1", Some(1), vec![item("A.1.a", Some(2), vec![])])]),
            item("B", Some(3), vec![]),
        ];
        let mut exp = HashSet::new();
        let model = VecModel::from(flatten_outline(&items, &exp));
        for row in [0, 1, 0, 0] {
            // expand A, expand A.1, collapse A, expand A again (A.1 stays expanded)
            toggle_row(&items, &mut exp, &model, row);
            assert_eq!(model.iter().collect::<Vec<_>>(), flatten_outline(&items, &exp));
        }
        assert_eq!(model.row_count(), 4);
    }
}
