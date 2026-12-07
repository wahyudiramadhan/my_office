use std::collections::BTreeSet;

/// Grid thumbnail width and cell pitch in logical px; keep in step with organize.slint.
pub const GRID_W: f32 = 160.0;
pub const GRID_STEP: (f32, f32) = (196.0, 256.0);

/// Page indexes to hold images for: visible rows plus one row each side. `w` is the grid area's own width,
/// the same value organize.slint derives its column count from.
pub fn grid_range(scroll_y: f32, w: f32, h: f32, n: u16) -> std::ops::Range<u16> {
    let cols = ((w / GRID_STEP.0).floor() as usize).max(1);
    let first = ((scroll_y / GRID_STEP.1).floor() as usize).saturating_sub(1);
    let last = ((scroll_y + h) / GRID_STEP.1).ceil() as usize + 1;
    (first * cols).min(n as usize) as u16..(last * cols).min(n as usize) as u16
}

/// Where inserted pages go: after the last selected page (`sel` is sorted), else at the end.
pub fn insert_at(sel: &[u16], page_count: u16) -> u16 {
    sel.last().map_or(page_count, |p| p + 1)
}

/// Selected pages in the organize grid (Ctrl/Cmd toggles, Shift selects a range from the anchor).
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Selection {
    pages: BTreeSet<u16>,
    anchor: Option<u16>,
}

impl Selection {
    pub fn click(&mut self, page: u16, toggle: bool, range: bool) {
        match (toggle, range, self.anchor) {
            (true, _, _) => {
                if !self.pages.remove(&page) {
                    self.pages.insert(page);
                }
                self.anchor = Some(page);
            }
            (false, true, Some(a)) => self.pages = (a.min(page)..=a.max(page)).collect(),
            _ => {
                self.pages = BTreeSet::from([page]);
                self.anchor = Some(page);
            }
        }
    }

    pub fn pages(&self) -> Vec<u16> {
        self.pages.iter().copied().collect()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_covers_visible_rows_and_one_more_each_side() {
        // 4 columns; rows 4 and 5 (pages 17-24) fully visible: y = 4 rows, h = 2 rows
        let r = grid_range(4.0 * 256.0, 800.0, 2.0 * 256.0, 60);
        assert_eq!(r, 12..28); // rows 3..=6: visible 4-5 plus one each side
        assert_eq!(grid_range(1e6, 800.0, 500.0, 60), 60..60);
    }

    #[test]
    fn insert_goes_after_last_selected_or_at_end() {
        assert_eq!(insert_at(&[1, 4], 9), 5);
        assert_eq!(insert_at(&[], 9), 9);
    }

    #[test]
    fn plain_click_selects_one() {
        let mut s = Selection::default();
        s.click(3, false, false);
        s.click(1, false, false);
        assert_eq!(s.pages(), [1]);
    }

    #[test]
    fn toggle_adds_and_removes() {
        let mut s = Selection::default();
        s.click(1, false, false);
        s.click(4, true, false);
        assert_eq!(s.pages(), [1, 4]);
        s.click(1, true, false);
        assert_eq!(s.pages(), [4]);
    }

    #[test]
    fn shift_selects_range_from_anchor() {
        let mut s = Selection::default();
        s.click(2, false, false);
        s.click(5, false, true);
        assert_eq!(s.pages(), [2, 3, 4, 5]);
        s.click(0, false, true);
        assert_eq!(s.pages(), [0, 1, 2]);
    }

    #[test]
    fn shift_without_anchor_is_plain() {
        let mut s = Selection::default();
        s.click(4, false, true);
        assert_eq!(s.pages(), [4]);
    }
}
