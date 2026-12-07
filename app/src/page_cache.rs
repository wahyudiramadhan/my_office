use pdf_core::{DocId, RenderedPage, Rotation};
use std::{collections::HashMap, sync::Arc};

pub const DEFAULT_BUDGET: usize = 256 * 1024 * 1024;

#[derive(Hash, Eq, PartialEq, Clone, Copy, Debug)]
pub struct PageKey {
    pub doc: DocId,
    pub page: u16,
    /// scale * 4, rounded
    pub scale_q: u16,
    pub rot: Rotation,
}

pub struct PageCache {
    budget: usize,
    used: usize,
    tick: u64,
    map: HashMap<PageKey, (u64, Arc<RenderedPage>)>,
}

impl PageCache {
    pub fn new(budget_bytes: usize) -> Self {
        PageCache { budget: budget_bytes, used: 0, tick: 0, map: HashMap::new() }
    }

    pub fn get(&mut self, k: &PageKey) -> Option<Arc<RenderedPage>> {
        self.tick += 1;
        let t = self.tick;
        self.map.get_mut(k).map(|e| {
            e.0 = t;
            e.1.clone()
        })
    }

    pub fn put(&mut self, k: PageKey, p: Arc<RenderedPage>) {
        self.tick += 1;
        self.used += p.rgba.len();
        if let Some((_, old)) = self.map.insert(k, (self.tick, p)) {
            self.used -= old.rgba.len();
        }
        // shortcut: O(n) scan per eviction; fine for the few dozen pages a budget holds
        while self.used > self.budget {
            let Some(oldest) = self.map.iter().min_by_key(|(_, e)| e.0).map(|(k, _)| *k) else { break };
            self.used -= self.map.remove(&oldest).unwrap().1.rgba.len();
        }
    }

    pub fn drop_doc(&mut self, doc: DocId) {
        self.map.retain(|k, e| {
            let keep = k.doc != doc;
            if !keep {
                self.used -= e.1.rgba.len();
            }
            keep
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(doc: u64, page: u16) -> PageKey {
        PageKey { doc: DocId(doc), page, scale_q: 4, rot: Rotation::R0 }
    }
    fn page() -> Arc<RenderedPage> {
        Arc::new(RenderedPage { width: 5, height: 5, rgba: vec![0; 100] })
    }

    #[test]
    fn page_cache_evicts_lru_within_byte_budget() {
        let mut c = PageCache::new(300);
        for i in 0..3 {
            c.put(key(1, i), page());
        }
        assert!(c.get(&key(1, 0)).is_some()); // refresh 0; 1 is now oldest
        c.put(key(1, 3), page());
        assert!(c.get(&key(1, 1)).is_none());
        assert!(c.get(&key(1, 0)).is_some() && c.get(&key(1, 2)).is_some() && c.get(&key(1, 3)).is_some());
        assert!(c.used <= 300);
    }

    #[test]
    fn drop_doc_removes_only_that_doc() {
        let mut c = PageCache::new(1000);
        c.put(key(1, 0), page());
        c.put(key(2, 0), page());
        c.drop_doc(DocId(1));
        assert!(c.get(&key(1, 0)).is_none() && c.get(&key(2, 0)).is_some());
        assert_eq!(c.used, 100);
    }
}
