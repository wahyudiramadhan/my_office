use std::collections::BTreeSet;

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
