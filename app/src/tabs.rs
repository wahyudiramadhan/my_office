use crate::layout::{Fit, ViewMode, MAX_ZOOM, MIN_ZOOM};
use pdf_core::{DocId, DocInfo, Rotation};

pub struct Tab {
    pub doc: DocInfo,
    pub zoom: f32,
    pub fit: Fit,
    pub rotation: Rotation,
    pub mode: ViewMode,
    pub page: u16,
    /// View mode to restore when Read mode ends.
    pub read_prev: Option<ViewMode>,
}

impl Tab {
    fn new(doc: DocInfo) -> Self {
        Tab { doc, zoom: 1.0, fit: Fit::Width, rotation: Rotation::R0, mode: ViewMode::Continuous, page: 0, read_prev: None }
    }
}

#[derive(Default)]
pub struct Tabs {
    pub tabs: Vec<Tab>,
    pub active: Option<DocId>,
}

pub enum TabAction {
    Open(DocInfo),
    Close(DocId),
    Activate(DocId),
    SetZoom(f32),
    SetFit(Fit),
    Rotate,
    SetMode(ViewMode),
    SetPage(u16),
    NextTab,
    EnterRead,
    LeaveRead,
    /// The document was edited (same id): new pages, page clamped. Keeps the tab's path (Save As may have moved it).
    Replace(DocInfo),
}

impl Tabs {
    fn index(&self, id: DocId) -> Option<usize> {
        self.tabs.iter().position(|t| t.doc.id == id)
    }

    pub fn active_tab(&self) -> Option<&Tab> {
        self.active.and_then(|id| self.tabs.iter().find(|t| t.doc.id == id))
    }

    fn active_mut(&mut self) -> Option<&mut Tab> {
        let id = self.active?;
        self.tabs.iter_mut().find(|t| t.doc.id == id)
    }

    /// Returns the doc id the caller must close in the worker, if any.
    pub fn apply(&mut self, a: TabAction) -> Option<DocId> {
        match a {
            TabAction::Open(d) => {
                let id = d.id;
                if self.index(id).is_none() {
                    self.tabs.push(Tab::new(d));
                }
                self.active = Some(id);
            }
            TabAction::Close(id) => {
                let i = self.index(id)?;
                self.tabs.remove(i);
                if self.active == Some(id) {
                    // right neighbour slides into index i; else the new last; else none
                    self.active = self.tabs.get(i).or(self.tabs.last()).map(|t| t.doc.id);
                }
                return Some(id);
            }
            TabAction::Activate(id) => {
                if self.index(id).is_some() {
                    self.active = Some(id);
                }
            }
            TabAction::SetZoom(z) => {
                if let Some(t) = self.active_mut() {
                    t.zoom = z.clamp(MIN_ZOOM, MAX_ZOOM);
                    t.fit = Fit::None;
                }
            }
            TabAction::SetFit(f) => {
                if let Some(t) = self.active_mut() {
                    t.fit = f;
                }
            }
            TabAction::Rotate => {
                if let Some(t) = self.active_mut() {
                    t.rotation = t.rotation.next();
                }
            }
            TabAction::SetMode(m) => {
                if let Some(t) = self.active_mut() {
                    t.mode = m;
                    t.read_prev = None; // an explicit choice (even inside Read) must survive leaving Read
                }
            }
            TabAction::SetPage(p) => {
                if let Some(t) = self.active_mut() {
                    t.page = p.min(t.doc.page_count.saturating_sub(1));
                }
            }
            TabAction::EnterRead => {
                if let Some(t) = self.active_mut() {
                    t.read_prev.get_or_insert(t.mode);
                    t.mode = ViewMode::TwoPage;
                }
            }
            TabAction::LeaveRead => {
                if let Some(t) = self.active_mut() {
                    if let Some(m) = t.read_prev.take() {
                        t.mode = m;
                    }
                }
            }
            TabAction::Replace(d) => {
                if let Some(i) = self.index(d.id) {
                    let t = &mut self.tabs[i];
                    t.doc = DocInfo { path: std::mem::take(&mut t.doc.path), ..d };
                    t.page = t.page.min(t.doc.page_count.saturating_sub(1));
                }
            }
            TabAction::NextTab => {
                if let Some(i) = self.active.and_then(|id| self.index(id)) {
                    self.active = Some(self.tabs[(i + 1) % self.tabs.len()].doc.id);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(id: u64, pages: u16) -> DocInfo {
        DocInfo { id: DocId(id), path: format!("/{id}.pdf").into(), title: None, page_count: pages, pages: vec![] }
    }
    fn three() -> Tabs {
        let mut t = Tabs::default();
        for i in 1..=3 {
            t.apply(TabAction::Open(doc(i, 5)));
        }
        t
    }

    #[test]
    fn open_adds_and_activates_and_reopen_only_activates() {
        let mut t = three();
        assert_eq!(t.tabs.len(), 3);
        assert_eq!(t.active, Some(DocId(3)));
        assert!(t.apply(TabAction::Open(doc(1, 5))).is_none());
        assert_eq!((t.tabs.len(), t.active), (3, Some(DocId(1))));
        let a = t.active_tab().unwrap();
        assert_eq!((a.zoom, a.fit, a.page), (1.0, Fit::Width, 0));
    }

    #[test]
    fn close_active_selects_right_then_left_then_none_and_returns_closed_id() {
        let mut t = three();
        t.apply(TabAction::Activate(DocId(2)));
        assert_eq!(t.apply(TabAction::Close(DocId(2))), Some(DocId(2)));
        assert_eq!(t.active, Some(DocId(3)));
        assert_eq!(t.apply(TabAction::Close(DocId(3))), Some(DocId(3)));
        assert_eq!(t.active, Some(DocId(1)));
        assert_eq!(t.apply(TabAction::Close(DocId(1))), Some(DocId(1)));
        assert_eq!(t.active, None);
        assert_eq!(t.apply(TabAction::Close(DocId(1))), None);
    }

    #[test]
    fn closing_an_inactive_tab_keeps_the_active_one() {
        let mut t = three();
        assert_eq!(t.apply(TabAction::Close(DocId(1))), Some(DocId(1)));
        assert_eq!((t.tabs.len(), t.active), (2, Some(DocId(3))));
    }

    #[test]
    fn set_zoom_clamps_and_sets_fit_none() {
        let mut t = three();
        t.apply(TabAction::SetZoom(99.0));
        let a = t.active_tab().unwrap();
        assert_eq!((a.zoom, a.fit), (MAX_ZOOM, Fit::None));
        t.apply(TabAction::SetZoom(0.0));
        assert_eq!(t.active_tab().unwrap().zoom, MIN_ZOOM);
    }

    #[test]
    fn rotate_cycles_four_steps() {
        let mut t = three();
        for _ in 0..4 {
            t.apply(TabAction::Rotate);
        }
        assert_eq!(t.active_tab().unwrap().rotation, Rotation::R0);
        t.apply(TabAction::Rotate);
        assert_eq!(t.active_tab().unwrap().rotation, Rotation::R90);
    }

    #[test]
    fn set_page_clamps_to_page_count() {
        let mut t = three();
        t.apply(TabAction::SetPage(40));
        assert_eq!(t.active_tab().unwrap().page, 4);
        Tabs::default().apply(TabAction::SetPage(1)); // no-op without tabs
    }

    #[test]
    fn read_mode_restores_per_tab() {
        let mut t = Tabs::default();
        t.apply(TabAction::Open(doc(1, 5)));
        t.apply(TabAction::Open(doc(2, 5)));
        t.apply(TabAction::Activate(DocId(1)));
        t.apply(TabAction::EnterRead);
        assert_eq!(t.active_tab().unwrap().mode, ViewMode::TwoPage);
        t.apply(TabAction::Activate(DocId(2)));
        t.apply(TabAction::SetMode(ViewMode::Single));
        t.apply(TabAction::EnterRead);
        t.apply(TabAction::EnterRead); // idempotent: must not overwrite read_prev
        assert_eq!(t.active_tab().unwrap().mode, ViewMode::TwoPage);
        t.apply(TabAction::LeaveRead);
        assert_eq!(t.active_tab().unwrap().mode, ViewMode::Single);
        t.apply(TabAction::Activate(DocId(1)));
        t.apply(TabAction::LeaveRead);
        assert_eq!(t.active_tab().unwrap().mode, ViewMode::Continuous);
    }

    #[test]
    fn set_mode_in_read_clears_read_prev() {
        let mut t = three();
        t.apply(TabAction::EnterRead);
        t.apply(TabAction::SetMode(ViewMode::Single));
        t.apply(TabAction::LeaveRead);
        assert_eq!(t.active_tab().unwrap().mode, ViewMode::Single);
    }

    #[test]
    fn replace_clamps_page() {
        let mut t = three();
        t.apply(TabAction::Activate(DocId(2)));
        t.apply(TabAction::SetPage(4));
        t.apply(TabAction::Activate(DocId(1)));
        t.apply(TabAction::Replace(doc(2, 3)));
        let tab = t.tabs.iter().find(|x| x.doc.id == DocId(2)).unwrap();
        assert_eq!((tab.page, tab.doc.page_count), (2, 3));
        assert_eq!(t.active, Some(DocId(1)), "replace does not activate");
    }

    #[test]
    fn next_tab_wraps() {
        let mut t = three();
        t.apply(TabAction::NextTab);
        assert_eq!(t.active, Some(DocId(1)));
        t.apply(TabAction::NextTab);
        assert_eq!(t.active, Some(DocId(2)));
    }
}
