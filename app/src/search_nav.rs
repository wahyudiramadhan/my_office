use pdf_core::{RectPt, SearchResult};

#[derive(Default)]
pub struct SearchNav {
    pub query: String,
    pub result: Option<SearchResult>,
    pub current: usize,
}

impl SearchNav {
    pub fn set_result(&mut self, query: String, r: SearchResult) {
        self.query = query;
        self.result = Some(r);
        self.current = 0;
    }

    fn total(&self) -> usize {
        self.result.as_ref().map_or(0, |r| r.hits.iter().map(|h| h.rects.len()).sum())
    }

    pub fn next(&mut self) {
        let n = self.total();
        if n > 0 {
            self.current = (self.current + 1) % n;
        }
    }

    pub fn prev(&mut self) {
        let n = self.total();
        if n > 0 {
            self.current = (self.current + n - 1) % n;
        }
    }

    /// Current match as (page, rect), counting every rect of every hit in order.
    pub fn current_hit(&self) -> Option<(u16, RectPt)> {
        self.result.as_ref()?.hits.iter().flat_map(|h| h.rects.iter().map(move |r| (h.page, *r))).nth(self.current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_core::SearchHit;

    fn r(x: f32) -> RectPt {
        RectPt { x, y: 0.0, w: 1.0, h: 1.0 }
    }
    fn res() -> SearchResult {
        SearchResult {
            hits: vec![SearchHit { page: 0, rects: vec![r(1.0), r(2.0)] }, SearchHit { page: 2, rects: vec![r(3.0)] }],
            truncated: false,
        }
    }

    #[test]
    fn next_prev_wrap_over_flattened_rects_and_new_result_resets() {
        let mut n = SearchNav::default();
        assert!(n.current_hit().is_none());
        n.next(); // no result: no panic
        n.set_result("a".into(), res());
        assert_eq!(n.current_hit(), Some((0, r(1.0))));
        n.next();
        n.next();
        assert_eq!(n.current_hit(), Some((2, r(3.0))));
        n.next();
        assert_eq!(n.current, 0);
        n.prev();
        assert_eq!(n.current_hit(), Some((2, r(3.0))));
        n.set_result("b".into(), res());
        assert_eq!(n.current, 0);
    }
}
