use crate::{
    annot_tool::{annot_at, drag_rect, is_drag, preview_path, rows, thin_points, Pending, Stroke, COLORS, STAMPS},
    settings::StoredSignature,
    sign_tool::{art, aspect, normalize, place},
    form_tool::{can_clear, click, field_at, on_switch, opens_fields, panel_rows, row_opens_editor, Click, Editing, FieldQueue},
    home,
    geometry::{rotate_rect, run_at, selected_text, unrotate_point},
    layout::{
        scroll_for_page,
        compute_layout, fit_zoom, next_zoom, page_after_scroll, render_scale, step_page, visible_pages, Fit, Layout, ViewMode,
        PX_PER_PT,
    },
    organize::{grid_range, Selection, GRID_W},
    page_cache::{PageCache, PageKey, DEFAULT_BUDGET},
    search_nav::{doc_has_text, SearchNav},
    shortcuts::{resolve, Shortcut},
    tabs::{Tab, TabAction, Tabs},
    worker::{Request, Response, Worker},
    sidebar::{flatten_outline, toggle_row},
    AnnotRow, FormRow, GridItem, HighlightRect, MainWindow, OutlineRow, PageItem, TabRow, ThumbItem,
};
use pdf_core::{AnnotInfo, AnnotKind, DocId, DocInfo, EditOp, FieldInfo, FieldKind, MarkupStyle, NewAnnot, OutlineItem, RenderedPage, Rotation, TextRun};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode, VecModel};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

const ZOOM_DEBOUNCE: Duration = Duration::from_millis(150);
const SEARCH_DEBOUNCE: Duration = Duration::from_millis(250);
/// Thumbnail width in logical px (the box in sidebar.slint).
const THUMB_W: f32 = 120.0;

/// (gen, doc, rotation, zoom, content w, content h, visible pages) as f32 bits.
type HlSig = (u64, DocId, Rotation, u32, u32, u32, Vec<u16>);

/// An annotation of an open document: (doc, page, /Annots index).
type AnnotRef = (DocId, u16, u32);

pub struct AppState {
    pub worker: Option<Worker>,
    pub tabs: Tabs,
    pub cache: PageCache,
    /// Images of the pages currently in the model; reused as stretched stand-ins while a zoom settles.
    shown: HashMap<u16, (PageKey, Image)>,
    /// Renders sent and not yet answered (failed ones stay, so they are not retried while still wanted).
    requested: HashSet<PageKey>,
    vw: f32,
    vh: f32,
    scroll_y: f32,
    /// scroll_y set by the last goto_page; see `page_after_scroll`.
    jump_target: Option<f32>,
    /// Page of the last goto_page; re-anchored when the viewport is resized (a panel appearing re-fits the zoom).
    jump_page: Option<u16>,
    /// Render scale (×4) last requested; a change starts the debounce.
    last_q: u16,
    debouncing: bool,
    /// Fraction of content height at the viewport centre, to restore after a zoom.
    anchor: Option<f32>,
    content_h: f32,
    timer: Timer,
    debug: bool,
    debug_first_render: bool,
    debug_first_thumb: bool,
    /// Sidebar models, set on the window once; rows are updated in place.
    thumbs: Rc<VecModel<ThumbItem>>,
    outline_rows: Rc<VecModel<OutlineRow>>,
    /// (doc, thumbnail scale_q) the thumbnail rows were built for.
    thumbs_for: Option<(DocId, u16)>,
    /// Thumbnail rows holding an image.
    thumbs_shown: HashSet<u16>,
    thumb_active: Option<u16>,
    /// Organize grid: model, (doc, scale_q) it was built for, rows holding an image, (scroll-y, width, height) from the UI.
    grid: Rc<VecModel<GridItem>>,
    grid_for: Option<(DocId, u16)>,
    grid_shown: HashSet<u16>,
    grid_view: (f32, f32, f32),
    grid_range: (u16, u16),
    page_sel: Selection,
    /// Outline per document with its expanded index paths.
    outlines: HashMap<DocId, (Vec<OutlineItem>, HashSet<Vec<usize>>)>,
    /// Text layer per page; None while requested.
    text: HashMap<(DocId, u16), Option<Arc<Vec<TextRun>>>>,
    /// Query in the search bar and the document it was sent for; responses for anything else are stale.
    search_query: String,
    search_doc: Option<DocId>,
    search: SearchNav,
    search_timer: Timer,
    /// MYOFFICE_DEBUG_SEARCH: query run once the document opens; the hit count goes to stderr.
    debug_search: Option<String>,
    /// (doc, page, anchor run, focus run), within one page.
    selection: Option<(DocId, u16, usize, usize)>,
    dragging: bool,
    /// Annotations per open document, as the worker last listed them.
    pub annots: HashMap<DocId, Vec<AnnotInfo>>,
    /// Drag in progress with Highlight, Pen or Draw.
    stroke: Option<Stroke>,
    /// The annotation text editor is open for this (doc, page, what).
    annot_pending: Option<(DocId, u16, Pending)>,
    /// Annotation picked in the Comments panel or with Select: (doc, page, /Annots index).
    annot_sel: Option<(DocId, u16, u32)>,
    /// The field last picked in the Form panel (doc, page, widget index), drawn until the next one or an edit.
    field_mark: Option<(DocId, u16, u32)>,
    /// Select pressed on an annotation over text: selected on release unless the pointer dragged (from this px).
    annot_click: Option<(AnnotRef, (f32, f32))>,
    /// Form fields per open document, as the worker last listed them (kept through an edit until listed again).
    pub fields: HashMap<DocId, Vec<FieldInfo>>,
    /// Documents whose form banner was closed with ✕.
    fields_hidden: HashSet<DocId>,
    /// Field open on the page: its document, the field, and the text being typed (None: its option list).
    field_open: Option<(DocId, FieldInfo, Option<Editing>)>,
    /// Field edits waiting for the document's edit in flight (typed text must not be lost to "Please wait…").
    field_queue: FieldQueue,
    /// The signature placed by Fill & Sign: from the settings, or saved this session (kept even if the settings could not be written).
    signature: Option<StoredSignature>,
    /// Strokes drawn in the "Create signature" canvas (canvas px).
    sign_ink: Vec<Vec<(f32, f32)>>,
    /// Bumped when search hits or the selection change; part of `hl_sig`.
    hl_gen: u64,
    /// What the highlights model was last built for, so scrolling inside the same pages skips the rebuild.
    hl_sig: Option<HlSig>,
    /// New was clicked and its blank PDF is still on the way.
    pending_blank: bool,
    /// Documents with unsaved edits (as the worker last reported).
    dirty: HashSet<DocId>,
    /// The window close was requested: dirty tabs are being confirmed one by one.
    exiting: bool,
    /// Edit/undo/redo sent and not answered yet; further edits of that document wait (they would race it).
    pending_edit: HashSet<DocId>,
    /// The Combine dialog's files (name, bytes), in order.
    combine_files: Vec<(String, Vec<u8>)>,
    /// Web: the recent list as IndexedDB last published it.
    #[cfg(target_arch = "wasm32")]
    web_recent: Vec<home::Entry>,
    /// Web: (name, bytes) of the last open sent, stored in IndexedDB once it opens.
    #[cfg(target_arch = "wasm32")]
    pending_bytes: Option<(String, Vec<u8>)>,
    /// Web: Insert is waiting for the file picker: (document, insert position).
    #[cfg(target_arch = "wasm32")]
    pending_insert: Option<(DocId, u16)>,
}

impl AppState {
    /// Forgets every render/thumbnail/grid result so a re-open rebuilds them (no tab left).
    fn clear_render_state(&mut self) {
        self.requested.clear();
        self.shown.clear();
        self.thumbs.set_vec(Vec::new());
        self.grid.set_vec(Vec::new());
        self.thumbs_shown.clear();
        self.grid_shown.clear();
        self.thumbs_for = None;
        self.grid_for = None;
        self.thumb_active = None;
        self.last_q = 0;
    }

    pub fn new(worker: Option<Worker>) -> Self {
        let debug = std::env::var("MYOFFICE_DEBUG").is_ok_and(|v| v == "1");
        AppState {
            worker,
            tabs: Tabs::default(),
            cache: PageCache::new(DEFAULT_BUDGET),
            shown: HashMap::new(),
            requested: HashSet::new(),
            vw: 0.0,
            vh: 0.0,
            scroll_y: 0.0,
            jump_target: None,
            jump_page: None,
            last_q: 0,
            debouncing: false,
            anchor: None,
            content_h: 0.0,
            timer: Timer::default(),
            debug,
            debug_first_render: debug,
            debug_first_thumb: debug,
            thumbs: Rc::new(VecModel::default()),
            outline_rows: Rc::new(VecModel::default()),
            thumbs_for: None,
            thumbs_shown: HashSet::new(),
            thumb_active: None,
            grid: Rc::new(VecModel::default()),
            grid_for: None,
            grid_shown: HashSet::new(),
            grid_view: (0.0, 0.0, 0.0),
            grid_range: (0, 0),
            page_sel: Selection::default(),
            outlines: HashMap::new(),
            text: HashMap::new(),
            search_query: String::new(),
            search_doc: None,
            search: SearchNav::default(),
            search_timer: Timer::default(),
            debug_search: std::env::var("MYOFFICE_DEBUG_SEARCH").ok().filter(|q| !q.is_empty()),
            selection: None,
            dragging: false,
            annots: HashMap::new(),
            stroke: None,
            annot_pending: None,
            annot_sel: None,
            field_mark: None,
            annot_click: None,
            fields: HashMap::new(),
            fields_hidden: HashSet::new(),
            field_open: None,
            field_queue: FieldQueue::default(),
            signature: None,
            sign_ink: Vec::new(),
            hl_gen: 0,
            hl_sig: None,
            pending_blank: false,
            dirty: HashSet::new(),
            exiting: false,
            pending_edit: HashSet::new(),
            combine_files: Vec::new(),
            #[cfg(target_arch = "wasm32")]
            web_recent: Vec::new(),
            #[cfg(target_arch = "wasm32")]
            pending_bytes: None,
            #[cfg(target_arch = "wasm32")]
            pending_insert: None,
        }
    }
}

fn zoom_of(t: &Tab, vw: f32, vh: f32) -> f32 {
    if t.fit == Fit::None || vw <= 0.0 {
        t.zoom
    } else {
        fit_zoom(&t.doc.pages, t.mode, t.rotation, t.fit, vw, vh)
    }
}

fn layout_of(t: &Tab, vw: f32, vh: f32) -> Layout {
    compute_layout(&t.doc.pages, t.mode, zoom_of(t, vw, vh), t.rotation, t.page)
}

fn to_image(p: &RenderedPage) -> Image {
    Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&p.rgba, p.width, p.height))
}

/// Rebuilds the page model for the visible pages and requests missing renders.
/// Returns true when the render scale changed and the caller must (re)start the debounce timer.
pub fn refresh_view(ui: &MainWindow, st: &mut AppState) -> bool {
    let Some(t) = st.tabs.active_tab() else {
        ui.set_pages(ModelRc::default());
        ui.set_page_count(0);
        ui.set_fields_banner(false);
        st.clear_render_state();
        if let Some(w) = &st.worker {
            w.set_wanted(HashSet::new());
        }
        return false;
    };
    let (doc, rot, page_count) = (t.doc.id, t.rotation, t.doc.page_count);
    // read live: `changed` callbacks do not fire for the initial size
    (st.vw, st.vh) = (ui.get_view_width(), ui.get_view_height());
    let zoom = zoom_of(t, st.vw, st.vh);
    let l = layout_of(t, st.vw, st.vh);
    st.content_h = l.content_h;
    if let Some(r) = st.anchor.take() {
        st.scroll_y = (r * l.content_h - st.vh / 2.0).clamp(0.0, (l.content_h - st.vh).max(0.0));
        ui.set_scroll_y(st.scroll_y);
    }

    let q = (render_scale(zoom, ui.window().scale_factor()) * 4.0).round() as u16;
    let mut restart_timer = false;
    if q != st.last_q {
        restart_timer = st.last_q != 0; // the first render is not debounced
        st.debouncing = restart_timer;
        st.last_q = q;
    }

    let vis = visible_pages(&l, st.scroll_y, st.vh.max(1.0), 2);
    let mut items = Vec::with_capacity(vis.len());
    let mut wanted = HashSet::new();
    let mut missing = Vec::new(); // in visible order, so the top page renders first
    let mut shown = HashMap::new();
    for &i in &vis {
        let key = PageKey { doc, page: i, scale_q: q, rot };
        let img = match st.shown.remove(&i) {
            Some((k, img)) if k == key => Some((k, img)),
            old => match st.cache.get(&key) {
                Some(p) => Some((key, to_image(&p))),
                None => {
                    wanted.insert(key);
                    missing.push(key);
                    old.filter(|(k, _)| k.doc == doc && k.rot == rot)
                }
            },
        };
        let p = l.placed.iter().find(|p| p.index == i).expect("visible page is placed");
        items.push(PageItem {
            index: i as i32,
            x: p.x,
            y: p.y,
            w: p.w,
            h: p.h,
            loaded: img.is_some(),
            image: img.as_ref().map(|(_, im)| im.clone()).unwrap_or_default(),
        });
        if let Some(e) = img {
            shown.insert(i, e);
        }
    }
    st.shown = shown;
    if let Some(w) = &st.worker {
        for &i in &vis {
            st.text.entry((doc, i)).or_insert_with(|| {
                w.send(Request::TextLayer(doc, i));
                None
            });
        }
    }

    let prev = st.tabs.active_tab().map_or(0, |t| t.page);
    let current = page_after_scroll(prev, st.jump_target, st.scroll_y, &l, st.vh);
    if st.jump_target.is_some_and(|t| (t - st.scroll_y).abs() >= 0.5) {
        st.jump_target = None; // the user scrolled away
        st.jump_page = None;
    }
    st.tabs.apply(TabAction::SetPage(current));
    if ui.get_organize_open() {
        wanted.clear(); // the grid covers the viewer: only its own renders matter
        missing.clear();
    }
    // one wanted set for both views: set_wanted replaces it, and the main pages render first
    for k in refresh_thumbs(ui, st, current) {
        if wanted.insert(k) {
            missing.push(k);
        }
    }

    for k in refresh_grid(ui, st) {
        if wanted.insert(k) {
            missing.push(k);
        }
    }

    if let (false, Some(w)) = (st.debouncing, &st.worker) {
        st.requested.retain(|k| wanted.contains(k));
        w.set_wanted(wanted);
        for k in missing {
            if st.requested.insert(k) {
                w.send(Request::Render(k));
            }
        }
    }

    ui.set_pages(ModelRc::new(VecModel::from(items)));
    let sig = (st.hl_gen, doc, rot, zoom.to_bits(), l.content_w.to_bits(), l.content_h.to_bits(), vis);
    if st.hl_sig.as_ref() != Some(&sig) {
        ui.set_highlights(ModelRc::new(VecModel::from(highlights(st, &l, &sig.6, zoom))));
        st.hl_sig = Some(sig);
    }
    ui.set_fields_banner(st.fields.get(&doc).is_some_and(|v| !v.is_empty()) && !st.fields_hidden.contains(&doc));
    place_field(ui, st, &l, zoom);
    ui.set_content_width(l.content_w);
    ui.set_content_height(l.content_h);
    ui.set_page(current as i32 + 1);
    ui.set_page_count(page_count as i32);
    ui.set_zoom_percent((zoom * 100.0).round() as i32);
    restart_timer
}

/// Search hits and the selection on the visible pages, in content px.
fn highlights(st: &AppState, l: &Layout, vis: &[u16], zoom: f32) -> Vec<HighlightRect> {
    let Some(t) = st.tabs.active_tab() else { return Vec::new() };
    let (doc, sc) = (t.doc.id, PX_PER_PT * zoom);
    let mut out = Vec::new();
    let mut push = |page: u16, r, kind| {
        let (Some(p), Some(&size)) = (l.placed.iter().find(|p| p.index == page), t.doc.pages.get(page as usize)) else {
            return;
        };
        let r = rotate_rect(r, size, t.rotation);
        out.push(HighlightRect { page: page as i32, x: p.x + r.x * sc, y: p.y + r.y * sc, w: r.w * sc, h: r.h * sc, kind });
    };
    // first, so hits and the selection draw over them; shown only while "Highlight fields" is on
    if !st.fields_hidden.contains(&doc) {
        for f in st.fields.get(&doc).into_iter().flatten().filter(|f| vis.contains(&f.page)) {
            push(f.page, f.rect, 4);
        }
    }
    if let Some((_, page, index)) = st.field_mark.filter(|m| m.0 == doc && vis.contains(&m.1)) {
        if let Some(f) = st.fields.get(&doc).into_iter().flatten().find(|f| f.page == page && f.index == index) {
            push(page, f.rect, 1);
        }
    }
    if let (Some(res), true) = (&st.search.result, st.search_doc == Some(doc)) {
        // numbered like SearchNav: every rect of every hit, in order
        let rects = res.hits.iter().flat_map(|h| h.rects.iter().map(move |r| (h.page, *r)));
        for (n, (page, r)) in rects.enumerate() {
            if vis.contains(&page) {
                push(page, r, if n == st.search.current { 1 } else { 0 });
            }
        }
    }
    if let Some((d, page, a, b)) = st.selection.filter(|s| s.0 == doc && vis.contains(&s.1)) {
        if let Some(Some(runs)) = st.text.get(&(d, page)) {
            for run in runs.iter().take(a.max(b) + 1).skip(a.min(b)) {
                push(page, run.rect, 2);
            }
        }
    }
    if let Some((_, page, index)) = st.annot_sel.filter(|s| s.0 == doc && vis.contains(&s.1)) {
        if let Some(a) = st.annots.get(&doc).and_then(|v| v.iter().find(|a| a.page == page && a.index == index)) {
            push(page, a.rect, 3);
        }
    }
    out
}

/// Shows the open field's editor (or option list) over the field's box, in content px.
fn place_field(ui: &MainWindow, st: &AppState, l: &Layout, zoom: f32) {
    let t = st.tabs.active_tab();
    let open = st.field_open.as_ref().filter(|o| t.is_some_and(|t| t.doc.id == o.0));
    let (Some(t), Some((_, f, editing))) = (t, open) else {
        ui.set_field_mode(0);
        return;
    };
    let (Some(p), Some(&size)) = (l.placed.iter().find(|p| p.index == f.page), t.doc.pages.get(f.page as usize)) else { return };
    let sc = PX_PER_PT * zoom;
    let r = rotate_rect(f.rect, size, t.rotation);
    ui.set_field_box(HighlightRect { page: f.page as i32, x: p.x + r.x * sc, y: p.y + r.y * sc, w: r.w * sc, h: r.h * sc, kind: 4 });
    // one line: the text about fills the box; several lines wrap at a form-like size
    let multiline = matches!(f.kind, FieldKind::Text { multiline: true });
    ui.set_field_font(if multiline { 10.0 * sc } else { f.rect.h.min(f.rect.w) * 0.7 * sc });
    ui.set_field_multiline(multiline);
    ui.set_field_mode(if editing.is_some() { 1 } else { 2 });
}

/// Sets the search status: hit count, or "no searchable text" when nothing matched and no page has text.
fn update_search_status(ui: &MainWindow, st: &AppState) {
    let Some(res) = &st.search.result else {
        ui.set_search_state(0);
        return;
    };
    ui.set_search_count(if res.truncated { "1000+".into() } else { res.hits.len().to_string().into() });
    let no_text = res.hits.is_empty()
        && st.search_doc.and_then(|d| {
            let n = st.tabs.tabs.iter().find(|t| t.doc.id == d)?.doc.page_count;
            doc_has_text(n, |i| st.text.get(&(d, i)).and_then(|o| o.as_ref()).map(|r| !r.is_empty()))
        }) == Some(false);
    ui.set_search_state(if no_text { 2 } else { 1 });
    if st.debug {
        eprintln!("search status: state {}, count {}", ui.get_search_state(), ui.get_search_count());
    }
}

/// Zero hits: the "no searchable text" status needs every page's text layer, so request the missing ones.
fn request_all_text(st: &mut AppState, doc: DocId) {
    let (Some(w), Some(t)) = (&st.worker, st.tabs.tabs.iter().find(|t| t.doc.id == doc)) else { return };
    if doc_has_text(t.doc.page_count, |i| st.text.get(&(doc, i)).and_then(|o| o.as_ref()).map(|r| !r.is_empty())) == Some(true) {
        return;
    }
    for i in 0..t.doc.page_count {
        st.text.entry((doc, i)).or_insert_with(|| {
            w.send(Request::TextLayer(doc, i));
            None
        });
    }
}

fn clear_search(st: &mut AppState) {
    st.search_timer.stop();
    st.search = SearchNav::default();
    st.search_doc = None;
    st.hl_gen += 1;
}

/// Drops the text layers, annotations, search and selection of a document that was edited or `closed`.
/// Until the worker lists the annotations again (`Response::Annots`), `annots` has no entry for it.
pub fn forget_doc(st: &mut AppState, id: DocId, closed: bool) {
    st.text.retain(|k, _| k.0 != id);
    st.annots.remove(&id);
    if closed {
        st.fields.remove(&id);
        st.fields_hidden.remove(&id);
        st.field_open.take_if(|o| o.0 == id);
        st.field_queue.clear(id);
    }
    // a closed document's editor adds nothing on OK; after an edit only an index-based one is stale
    if st.annot_pending.as_ref().is_some_and(|p| p.0 == id && (closed || !p.2.survives_edit())) {
        st.annot_pending = None;
    }
    if st.search_doc == Some(id) {
        clear_search(st);
    }
    if st.selection.is_some_and(|s| s.0 == id) {
        st.selection = None;
        st.hl_gen += 1;
    }
    // after an edit the indices may have moved (an edited FreeText goes last)
    if st.annot_sel.is_some_and(|s| s.0 == id) {
        st.annot_sel = None;
        st.hl_gen += 1;
    }
}

/// Comments panel rows for the active document.
fn set_annot_rows(ui: &MainWindow, st: &AppState) {
    let doc = st.tabs.active_tab().map(|t| t.doc.id);
    let annots = doc.and_then(|d| st.annots.get(&d)).map_or(&[][..], |v| v.as_slice());
    let sel = st.annot_sel.filter(|s| Some(s.0) == doc).map(|s| (s.1, s.2));
    let items: Vec<AnnotRow> = rows(annots, sel, home::local_offset_s())
        .into_iter()
        .map(|r| {
            let (icon, title) = match r.kind {
                AnnotKind::Note => ("message-square", "Note"),
                AnnotKind::Highlight => ("highlighter", "Highlight"),
                AnnotKind::Underline => ("highlighter", "Underline"),
                AnnotKind::StrikeOut => ("highlighter", "Strikeout"),
                AnnotKind::Squiggly => ("highlighter", "Squiggly"),
                AnnotKind::Ink => ("pen", "Drawing"),
                AnnotKind::Square => ("square", "Rectangle"),
                AnnotKind::FreeText => ("type", "Text box"),
                AnnotKind::Stamp => ("stamp", "Stamp"),
                AnnotKind::Signature => ("stamp", "Signature"),
                AnnotKind::Other => ("file-text", "Annotation"),
            };
            AnnotRow {
                header: r.header,
                page: r.page as i32,
                index: r.index as i32,
                icon: if r.header { Image::default() } else { crate::icons::get(icon) },
                title: title.into(),
                text: r.text.into(),
                author: r.author.into(),
                when: r.when.into(),
                selected: r.selected,
                editable: r.editable,
            }
        })
        .collect();
    ui.set_annot_rows(ModelRc::new(VecModel::from(items)));
}

/// Form panel rows for the active document.
fn set_form_rows(ui: &MainWindow, st: &AppState) {
    let fields = st.tabs.active_tab().and_then(|t| st.fields.get(&t.doc.id)).map_or(&[][..], |v| v.as_slice());
    let items: Vec<FormRow> = panel_rows(fields)
        .into_iter()
        .map(|r| FormRow {
            header: r.header,
            page: r.page as i32,
            index: r.index as i32,
            icon: if r.header { Image::default() } else { crate::icons::get(r.icon) },
            label: r.label.into(),
            value: r.value.into(),
            locked: r.locked,
        })
        .collect();
    ui.set_form_rows(ModelRc::new(VecModel::from(items)));
    ui.set_can_clear_form(can_clear(fields));
}

/// Selects an annotation of the active document (or none) and shows it in the panel and on the page.
fn select_annot(ui: &MainWindow, st: &Rc<RefCell<AppState>>, sel: Option<(DocId, u16, u32)>) {
    {
        let mut s = st.borrow_mut();
        if s.annot_sel == sel {
            return;
        }
        s.annot_sel = sel;
        s.hl_gen += 1;
        set_annot_rows(ui, &s);
    }
    refresh(ui, st);
}

/// Search belongs to one document: drops it (and the search bar) unless it is for `keep`.
fn drop_foreign_search(ui: &MainWindow, st: &mut AppState, keep: DocId) {
    if st.search_doc.is_some_and(|d| d != keep) {
        clear_search(st);
        // these setters don't fire Rust callbacks
        ui.set_search_query("".into());
        ui.set_search_open(false);
        update_search_status(ui, st);
    }
}

fn refresh_tabs(ui: &MainWindow, st: &AppState) {
    let rows: Vec<TabRow> = st
        .tabs
        .tabs
        .iter()
        .map(|t| {
            let name = t.doc.path.file_name().map(|n| n.to_string_lossy().into_owned());
            let name = name.or_else(|| t.doc.title.clone()).unwrap_or_default();
            let dirty = st.dirty.contains(&t.doc.id);
            TabRow {
                id: t.doc.id.0 as i32,
                name: if dirty { format!("• {name}") } else { name }.into(),
                path: t.doc.path.display().to_string().into(),
                dirty,
            }
        })
        .collect();
    ui.set_tabs(ModelRc::new(VecModel::from(rows)));
    #[cfg(target_arch = "wasm32")]
    crate::web::set_unsaved(!st.dirty.is_empty());
    ui.set_active_tab(st.tabs.active.map_or(-1, |d| d.0 as i32));
}

/// What the active tab must do to match the mode bar.
fn read_step(ui: &MainWindow) -> TabAction {
    if ui.get_mode() == "read" { TabAction::EnterRead } else { TabAction::LeaveRead }
}

fn set_tools(ui: &MainWindow, mode: &str) {
    let items: Vec<_> = crate::commands::tools(crate::commands::Mode::from_str(mode)).into_iter().map(crate::icons::command_item).collect();
    ui.set_tools(ModelRc::new(VecModel::from(items)));
}

fn set_palette(ui: &MainWindow, query: &str) {
    let items: Vec<_> = crate::commands::filter(query).into_iter().map(crate::icons::command_item).collect();
    ui.set_palette_items(ModelRc::new(VecModel::from(items)));
}

/// Text of the Info popup: file name, page count and the size of page 1.
fn info_text(d: &DocInfo) -> String {
    let name = d.path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let n = d.page_count;
    let mut t = format!("{name}\n{n} {}", if n == 1 { "page" } else { "pages" });
    if let Some(p) = d.pages.first() {
        let (w, h) = (p.width_pt, p.height_pt);
        let mm = |v: f32| (v * 25.4 / 72.0).round();
        t += &format!("\n{} × {} mm\n{:.2} × {:.2} in", mm(w), mm(h), w / 72.0, h / 72.0);
    }
    t
}

/// Applies a tab action that changes which document shows (activate, next, close) and brings the view along.
fn switch_tab(ui: &MainWindow, st: &Rc<RefCell<AppState>>, a: TabAction) {
    commit_field(ui, st);
    let (before, page) = {
        let mut s = st.borrow_mut();
        let before = s.tabs.active;
        if let Some(id) = s.tabs.apply(a) {
            if let Some(w) = &s.worker {
                w.send(Request::Close(id));
            }
            s.cache.drop_doc(id);
            s.outlines.remove(&id);
            s.dirty.remove(&id);
            s.pending_edit.remove(&id);
            forget_doc(&mut s, id, true);
        }
        // a tab left in Read mode comes back to its own mode once Read is off
        if s.tabs.active != before {
            s.tabs.apply(read_step(ui));
            s.annot_sel = None;
            s.hl_gen += 1;
        }
        (before, s.tabs.active_tab().map(|t| (t.doc.id, t.page)))
    };
    match page {
        None => ui.set_show_home(true),
        Some((id, p)) => {
            let changed = before != Some(id);
            drop_foreign_search(ui, &mut st.borrow_mut(), id);
            if changed {
                goto_page(ui, st, p as i64);
            }
        }
    }
    refresh_tabs(ui, &st.borrow());
    set_annot_rows(ui, &st.borrow());
    set_form_rows(ui, &st.borrow());
    refresh(ui, st);
}

/// Recent files from the desktop store.
#[cfg(not(target_arch = "wasm32"))]
fn recent_entries() -> Vec<home::Entry> {
    crate::recent::recent_file().map(|f| crate::recent::to_entries(&crate::recent::load_recent(&f))).unwrap_or_default()
}

fn refresh_recent(ui: &MainWindow, st: &AppState) {
    #[cfg(not(target_arch = "wasm32"))]
    let (entries, _) = (&recent_entries(), st);
    #[cfg(target_arch = "wasm32")]
    let entries = &st.web_recent;
    let rows = home::rows(entries, &ui.get_recent_query(), home::now_ms(), home::local_offset_s());
    ui.set_recent(ModelRc::new(VecModel::from(rows)));
}

pub(crate) fn send(st: &RefCell<AppState>, r: Request) {
    if let Some(w) = &st.borrow().worker {
        w.send(r);
    }
}

/// Asks where to save a new blank PDF, writes it and opens it.
#[cfg(not(target_arch = "wasm32"))]
fn save_blank(st: &Rc<RefCell<AppState>>, bytes: Vec<u8>) {
    let entries = recent_entries();
    let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
    let dialog = rfd::AsyncFileDialog::new().set_file_name(home::untitled_name(&names)).add_filter("PDF", &["pdf"]);
    let st = Rc::downgrade(st);
    let spawned = slint::spawn_local(async move {
        let Some(f) = dialog.save_file().await else { return };
        let path = f.path().to_path_buf();
        // shortcut: errors go to stderr until Task 11b adds toasts
        if let Err(e) = std::fs::write(&path, bytes) {
            eprintln!("cannot save {}: {e}", path.display());
            return;
        }
        if let Some(st) = st.upgrade() {
            send(&st, Request::Open { path, password: None });
        }
    });
    if let Err(e) = spawned {
        eprintln!("cannot show the save dialog: {e}");
    }
}

/// Updates the thumbnail rows (images of visible rows, active marker) and returns the keys still to render.
fn refresh_thumbs(ui: &MainWindow, st: &mut AppState, current: u16) -> Vec<PageKey> {
    let Some(t) = st.tabs.active_tab() else { return Vec::new() };
    let (doc, n) = (t.doc.id, t.doc.page_count);
    // one scale per document so every thumbnail hits the cache
    let widest = t.doc.pages.iter().map(|p| p.width_pt).fold(1.0, f32::max);
    let q = (render_scale(THUMB_W / (widest * PX_PER_PT), ui.window().scale_factor()) * 4.0).round() as u16;
    if st.thumbs_for.map(|(d, _)| d) != Some(doc) {
        set_outline(st, doc);
    }
    if st.thumbs_for != Some((doc, q)) {
        st.thumbs_for = Some((doc, q));
        st.thumbs_shown.clear();
        st.thumb_active = None;
        let row = |i| ThumbItem { index: i as i32, image: Image::default(), loaded: false, active: false };
        st.thumbs.set_vec((0..n).map(row).collect::<Vec<_>>());
    }
    let set = |i: u16, f: &dyn Fn(&mut ThumbItem)| {
        if let Some(mut r) = st.thumbs.row_data(i as usize) {
            f(&mut r);
            st.thumbs.set_row_data(i as usize, r);
        }
    };
    if st.thumb_active != Some(current) {
        if let Some(a) = st.thumb_active {
            set(a, &|r| r.active = false);
        }
        set(current, &|r| r.active = true);
        st.thumb_active = Some(current);
        ui.set_active_page(current as i32);
    }

    let row_h = ui.get_thumb_row_height().max(1.0);
    let y = ui.get_thumbs_scroll_y();
    let first = ((y / row_h).floor() as usize).saturating_sub(1);
    let last = (((y + ui.get_thumbs_view_height()) / row_h).ceil() as usize + 1).min(n as usize);
    let range = first as u16..last as u16;
    // drop images scrolled out of view so a long document keeps RAM flat
    for i in st.thumbs_shown.clone() {
        if !range.contains(&i) {
            set(i, &|r| (r.image, r.loaded) = (Image::default(), false));
            st.thumbs_shown.remove(&i);
        }
    }
    let mut missing = Vec::new();
    for i in range {
        if st.thumbs_shown.contains(&i) {
            continue;
        }
        // thumbnails ignore the viewer rotation
        let key = PageKey { doc, page: i, scale_q: q, rot: Rotation::R0 };
        match st.cache.get(&key) {
            Some(p) => {
                let im = to_image(&p);
                set(i, &|r| (r.image, r.loaded) = (im.clone(), true));
                st.thumbs_shown.insert(i);
            }
            None => missing.push(key),
        }
    }
    missing
}

/// Updates the organize grid (images of visible rows ± 1) and returns the keys still to render.
fn refresh_grid(ui: &MainWindow, st: &mut AppState) -> Vec<PageKey> {
    let Some(t) = st.tabs.active_tab() else { return Vec::new() };
    let (doc, n) = (t.doc.id, t.doc.page_count);
    let widest = t.doc.pages.iter().map(|p| p.width_pt).fold(1.0, f32::max);
    let q = (render_scale(GRID_W / (widest * PX_PER_PT), ui.window().scale_factor()) * 4.0).round() as u16;
    let (y, w, h) = st.grid_view;
    let open = h > 0.0; // the grid reports height 0 while closed
    if !open && st.grid_shown.is_empty() {
        return Vec::new();
    }
    if st.grid_for != Some((doc, q)) {
        if st.grid_for.map(|(d, _)| d) != Some(doc) {
            st.page_sel.clear();
            ui.set_selected_count(0);
        }
        st.grid_for = Some((doc, q));
        st.grid_shown.clear();
        let sel = st.page_sel.pages();
        let row = |i| GridItem { index: i as i32, image: Image::default(), loaded: false, selected: sel.contains(&i) };
        st.grid.set_vec((0..n).map(row).collect::<Vec<_>>());
    }
    let range = if open { grid_range(y, w, h, n) } else { 0..0 };
    if st.debug && open && st.grid_range != (range.start, range.end) {
        eprintln!("grid: pages {}..{} of {n}", range.start, range.end);
    }
    st.grid_range = (range.start, range.end);
    let set = |i: u16, f: &dyn Fn(&mut GridItem)| {
        if let Some(mut r) = st.grid.row_data(i as usize) {
            f(&mut r);
            st.grid.set_row_data(i as usize, r);
        }
    };
    for i in st.grid_shown.clone() {
        if !range.contains(&i) {
            set(i, &|r| (r.image, r.loaded) = (Image::default(), false));
            st.grid_shown.remove(&i);
        }
    }
    let mut missing = Vec::new();
    for i in range {
        if st.grid_shown.contains(&i) {
            continue;
        }
        let key = PageKey { doc, page: i, scale_q: q, rot: Rotation::R0 };
        match st.cache.get(&key) {
            Some(p) => {
                let im = to_image(&p);
                set(i, &|r| (r.image, r.loaded) = (im.clone(), true));
                st.grid_shown.insert(i);
            }
            None => missing.push(key),
        }
    }
    if st.debug && !missing.is_empty() {
        eprintln!("grid: waiting for pages {:?}", missing.iter().map(|k| k.page).collect::<Vec<_>>());
    }
    missing
}

/// Shows the outline of `doc` (empty until the worker answers).
fn set_outline(st: &AppState, doc: DocId) {
    let rows = st.outlines.get(&doc).map_or_else(Vec::new, |(items, exp)| flatten_outline(items, exp));
    st.outline_rows.set_vec(rows);
}

fn toggle_outline(st: &mut AppState, row: usize) {
    let Some((doc, _)) = st.thumbs_for else { return };
    if let Some((items, exp)) = st.outlines.get_mut(&doc) {
        toggle_row(items, exp, &st.outline_rows, row);
    }
}

thread_local! {
    static STATE: RefCell<Option<Rc<RefCell<AppState>>>> = const { RefCell::new(None) };
}

fn refresh(ui: &MainWindow, st: &Rc<RefCell<AppState>>) {
    let mut s = st.borrow_mut();
    if refresh_view(ui, &mut s) {
        let (weak, st2) = (ui.as_weak(), Rc::downgrade(st));
        s.timer.start(TimerMode::SingleShot, ZOOM_DEBOUNCE, move || {
            if let (Some(ui), Some(st)) = (weak.upgrade(), st2.upgrade()) {
                st.borrow_mut().debouncing = false;
                refresh(&ui, &st);
            }
        });
    }
}

fn handle_response(ui: &MainWindow, st: &Rc<RefCell<AppState>>, r: Response) {
    {
        let mut s = st.borrow_mut();
        match r {
            Response::Opened(Ok(info), _path) => {
                drop_foreign_search(ui, &mut s, info.id);
                #[cfg(target_arch = "wasm32")]
                if let Some((name, bytes)) = s.pending_bytes.take_if(|(n, _)| _path == std::path::Path::new(n)) {
                    crate::web::recent_put(&name, &bytes, false);
                }
                // a combined document has a relative path and joins Recent when saved
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(f) = crate::recent::recent_file().filter(|_| info.path.is_absolute()) {
                    if let Err(e) = crate::recent::push_recent(&f, &info.path, home::now_ms()) {
                        eprintln!("cannot save the recent list: {e}");
                    }
                }
                if let Some(w) = &s.worker {
                    w.send(Request::Outline(info.id));
                    w.send(Request::Annots(info.id));
                    w.send(Request::Fields(info.id));
                }
                // goes through the search bar's own path, so the status logic runs too
                if let (Some(w), Some(q)) = (&s.worker, s.debug_search.clone()) {
                    w.send(Request::Search(info.id, q.clone()));
                    (s.search_query, s.search_doc) = (q.clone(), Some(info.id));
                    ui.set_search_query(q.into());
                    ui.set_search_open(true);
                }
                s.tabs.apply(TabAction::Open(info));
                s.tabs.apply(read_step(ui));
                refresh_tabs(ui, &s);
                s.scroll_y = 0.0;
                ui.set_scroll_y(0.0);
                ui.set_show_home(false);
                ui.set_left_open(true);
                ui.set_right_panel("pages".into());
                refresh_recent(ui, &s);
            }
            // shortcut: errors go to stderr until Task 11 adds dialogs/toasts via open_flow
            Response::Opened(Err(e), path) => {
                eprintln!("cannot open {}: {e}", path.display());
                #[cfg(target_arch = "wasm32")]
                s.pending_bytes.take_if(|(n, _)| path == std::path::Path::new(n));
                refresh_recent(ui, &s); // a file that is gone drops out of the list
                return;
            }
            Response::Rendered(k, Ok(p)) => {
                if s.debug_first_thumb && s.thumbs_for == Some((k.doc, k.scale_q)) && k.rot == Rotation::R0 {
                    s.debug_first_thumb = false;
                    eprintln!("rendered thumbnail {} {}x{}", k.page, p.width, p.height);
                } else if s.debug_first_render {
                    s.debug_first_render = false;
                    eprintln!("rendered page {} {}x{}", k.page, p.width, p.height);
                }
                s.requested.remove(&k);
                s.cache.put(k, p);
            }
            Response::Rendered(k, Err(e)) => {
                eprintln!("render of page {} failed: {e}", k.page);
                return;
            }
            Response::Outline(id, Ok(items)) => {
                if s.debug {
                    eprintln!("outline: {} top-level entries", items.len());
                }
                s.outlines.insert(id, (items, HashSet::new()));
                if s.thumbs_for.is_some_and(|(d, _)| d == id) {
                    set_outline(&s, id);
                }
                return;
            }
            Response::Outline(_, Err(e)) => {
                eprintln!("cannot read outline: {e}");
                return;
            }
            Response::Annots(id, res) => {
                match res {
                    Ok(a) if s.tabs.tabs.iter().any(|t| t.doc.id == id) => {
                        s.annots.insert(id, a);
                        set_annot_rows(ui, &s);
                    }
                    Ok(_) => {} // closed meanwhile
                    Err(e) => eprintln!("cannot read annotations: {e}"),
                }
                return;
            }
            Response::Fields(id, res) => match res {
                Ok(f) if s.tabs.tabs.iter().any(|t| t.doc.id == id) => {
                    s.fields.insert(id, f);
                    s.field_mark = None;
                    s.hl_gen += 1;
                    set_form_rows(ui, &s);
                }
                Ok(_) => return, // closed meanwhile
                Err(e) => {
                    eprintln!("cannot read form fields: {e}");
                    return;
                }
            },
            Response::TextLayer(id, page, res) => {
                if !s.tabs.tabs.iter().any(|t| t.doc.id == id) {
                    return; // closed meanwhile
                }
                let runs = res.unwrap_or_else(|e| {
                    eprintln!("cannot read text of page {page}: {e}");
                    Arc::default() // kept empty so it is not requested again
                });
                if s.debug {
                    eprintln!("text layer: page {page}, {} runs", runs.len());
                }
                s.text.insert((id, page), Some(runs));
                if s.search_doc == Some(id) && s.search.result.as_ref().is_some_and(|r| r.hits.is_empty()) {
                    update_search_status(ui, &s);
                }
                return;
            }
            Response::Blank(res) => {
                if !std::mem::take(&mut s.pending_blank) {
                    return;
                }
                match res {
                    #[cfg(not(target_arch = "wasm32"))]
                    Ok(bytes) => save_blank(st, bytes),
                    #[cfg(target_arch = "wasm32")]
                    Ok(bytes) => {
                        let name = home::untitled_name(&s.web_recent.iter().map(|e| e.name.as_str()).collect::<Vec<_>>());
                        send_bytes(&mut s, name, bytes);
                    }
                    Err(e) => eprintln!("cannot create a blank PDF: {e}"),
                }
                return;
            }
            Response::Edited(id, res, (dirty, ..)) => {
                s.pending_edit.remove(&id);
                // queued field edits go one at a time, each after the previous answer (even a failed one)
                if let Some(op) = s.field_queue.next(id) {
                    if let Some(w) = &s.worker {
                        w.send(Request::Edit(id, op));
                        s.pending_edit.insert(id);
                    }
                }
                let info = match res {
                    Ok(Some(info)) => info,
                    Ok(None) => return, // nothing to undo/redo
                    // only an inserted file can ask for a password: the open document's own is kept by the store
                    Err(pdf_core::CoreError::PasswordRequired | pdf_core::CoreError::WrongPassword) => {
                        ui.invoke_show_toast("Encrypted files can't be inserted yet".into());
                        return;
                    }
                    Err(pdf_core::CoreError::InvalidEdit(m)) if m == "no text there" => {
                        ui.invoke_show_toast("No text there".into());
                        return;
                    }
                    // a field op aimed at a widget that has since moved (pdf-core matched name/export): nothing was written
                    Err(pdf_core::CoreError::InvalidEdit(m)) if m == "the form changed, try again" => {
                        s.field_open = None;
                        ui.set_field_mode(0);
                        if let Some(w) = &s.worker {
                            w.send(Request::Fields(id));
                        }
                        ui.invoke_show_toast("The form changed — try again".into());
                        return;
                    }
                    Err(pdf_core::CoreError::InvalidEdit(m)) => {
                        ui.invoke_show_toast(format!("Couldn't edit: {m}").into());
                        return;
                    }
                    Err(e) => {
                        ui.invoke_show_toast(format!("Couldn't edit: {e}").into());
                        return;
                    }
                };
                if !s.tabs.tabs.iter().any(|t| t.doc.id == id) {
                    return; // closed meanwhile
                }
                set_dirty(&mut s, id, dirty);
                doc_edited(ui, &mut s, info);
                refresh_tabs(ui, &s);
            }
            Response::Saved(id, path, res, then_close, (dirty, ..)) => {
                if let Err(e) = res {
                    s.exiting = false;
                    ui.invoke_show_toast(format!("Couldn't save: {e}").into());
                    return;
                }
                let Some(t) = s.tabs.tabs.iter_mut().find(|t| t.doc.id == id) else { return };
                t.doc.path = path.clone(); // the store's canonical path (worker sends info.path on success)
                set_dirty(&mut s, id, dirty);
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(f) = crate::recent::recent_file() {
                    if let Err(e) = crate::recent::push_recent(&f, &path, home::now_ms()) {
                        eprintln!("cannot save the recent list: {e}");
                    }
                }
                refresh_recent(ui, &s);
                refresh_tabs(ui, &s);
                ui.invoke_show_toast("Saved".into());
                drop(s);
                if then_close {
                    close_now(ui, st, id);
                }
                return;
            }
            Response::Combined(res) => {
                drop(s);
                return combined(ui, st, res);
            }
            Response::Protected(r) => return crate::protect_tool::done(ui, r),
            Response::Exported(res, had_password) => {
                let msg = match res {
                    Ok(n) => {
                        let mut m = format!("Exported {n} {}", if n == 1 { "file" } else { "files" });
                        if had_password {
                            m += ". Exported files are not password-protected";
                        }
                        m
                    }
                    Err(e) => format!("Couldn't export: {e}"),
                };
                ui.invoke_show_toast(msg.into());
                return;
            }
            Response::Searched(id, q, res) => {
                if s.debug_search.as_deref() == Some(q.as_str()) {
                    s.debug_search = None;
                    match &res {
                        Ok(r) => eprintln!("search {q:?}: {} hits", r.hits.len()),
                        Err(e) => eprintln!("search {q:?} failed: {e}"),
                    }
                }
                if s.search_doc != Some(id) || s.search_query != q {
                    return; // stale: the query or document changed since it was sent
                }
                match res {
                    Ok(r) => {
                        let empty = r.hits.is_empty();
                        s.search.set_result(q, r);
                        if empty {
                            request_all_text(&mut s, id);
                        }
                        update_search_status(ui, &s);
                    }
                    Err(e) => {
                        eprintln!("search failed: {e}");
                        return;
                    }
                }
                drop(s);
                show_hit(ui, st);
                return;
            }
        }
    }
    refresh(ui, st);
}

/// Dirty, or an edit is still on its way (it will most likely make it dirty).
fn unsaved(s: &AppState, id: DocId) -> bool {
    s.dirty.contains(&id) || s.pending_edit.contains(&id)
}

fn set_dirty(s: &mut AppState, id: DocId, dirty: bool) {
    if dirty {
        s.dirty.insert(id);
    } else {
        s.dirty.remove(&id);
    }
}

/// The worker replaced `info.id`'s pages (edit, undo, redo; same id): forgets everything derived from the old pages.
/// Renders of the old pages cannot arrive later: the worker answers in order, so they all came before `Edited`.
fn doc_edited(ui: &MainWindow, s: &mut AppState, info: DocInfo) {
    let id = info.id;
    let same_count = s.tabs.tabs.iter().any(|t| t.doc.id == id && t.doc.page_count == info.page_count);
    s.tabs.apply(TabAction::Replace(info));
    s.cache.drop_doc(id);
    s.requested.retain(|k| k.doc != id);
    s.shown.retain(|_, (k, _)| k.doc != id);
    s.outlines.remove(&id);
    if let Some(w) = &s.worker {
        w.send(Request::Outline(id));
        w.send(Request::Annots(id));
        w.send(Request::Fields(id));
    }
    if s.search_doc == Some(id) {
        ui.set_search_query("".into());
        ui.set_search_open(false);
    }
    forget_doc(s, id, false);
    set_annot_rows(ui, s);
    update_search_status(ui, s);
    s.hl_gen += 1;
    if s.thumbs_for.is_some_and(|(d, _)| d == id) {
        s.thumbs_for = None;
    }
    if s.grid_for.is_some_and(|(d, _)| d == id) {
        // same page count (rotate): rebuild the grid but keep the page selection; else refresh_grid clears it
        s.grid_for = if same_count { Some((id, 0)) } else { None };
    }
}

/// Closes `id` without asking, then goes on with a pending app exit.
fn close_now(ui: &MainWindow, st: &Rc<RefCell<AppState>>, id: DocId) {
    switch_tab(ui, st, TabAction::Close(id));
    continue_exit(ui, st);
}

/// Closes a tab; a dirty one asks Save / Don't save / Cancel first.
fn close_tab(ui: &MainWindow, st: &Rc<RefCell<AppState>>, id: DocId) {
    commit_field(ui, st); // first, so a value typed into this tab counts as unsaved
    if unsaved(&st.borrow(), id) {
        return confirm_close(ui, st, id);
    }
    switch_tab(ui, st, TabAction::Close(id));
}

/// The user asked to quit (window close button, Cmd+Q): true when nothing is unsaved;
/// otherwise starts the Save / Don't save / Cancel flow, which quits once every tab is settled.
#[cfg(not(target_arch = "wasm32"))]
fn may_quit(ui: &MainWindow, st: &Rc<RefCell<AppState>>) -> bool {
    if st.borrow().exiting {
        return false; // its dialogs are already on the way
    }
    commit_field(ui, st); // a value still being typed counts as unsaved
    let any = { let b = st.borrow(); b.tabs.tabs.iter().any(|t| unsaved(&b, t.doc.id)) };
    if !any {
        return true;
    }
    st.borrow_mut().exiting = true;
    continue_exit(ui, st);
    false
}

/// During an app exit: asks about the next dirty tab, or quits when none is left.
fn continue_exit(ui: &MainWindow, st: &Rc<RefCell<AppState>>) {
    let next = {
        let s = st.borrow();
        if !s.exiting {
            return;
        }
        s.tabs.tabs.iter().map(|t| t.doc.id).find(|&d| unsaved(&s, d))
    };
    match next {
        Some(id) => {
            switch_tab(ui, st, TabAction::Activate(id));
            ui.set_show_home(false);
            close_tab(ui, st, id);
        }
        None => {
            st.borrow_mut().exiting = false;
            let _ = slint::quit_event_loop();
        }
    }
}

/// File name of `id`'s tab ("" if closed).
fn tab_file_name(s: &AppState, id: DocId) -> String {
    s.tabs.tabs.iter().find(|t| t.doc.id == id).map_or(String::new(), |t| {
        t.doc.path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())
    })
}

/// The answer to "Save changes?": "save" | "discard" | anything else cancels (and a pending exit).
fn confirmed(ui: &MainWindow, st: &Rc<RefCell<AppState>>, id: DocId, choice: &str) {
    match choice {
        "save" => save_doc(st, id, false, true),
        "discard" => close_now(ui, st, id),
        _ => st.borrow_mut().exiting = false,
    }
}

#[cfg(target_arch = "wasm32")]
fn confirm_close(ui: &MainWindow, st: &Rc<RefCell<AppState>>, id: DocId) {
    let name = tab_file_name(&st.borrow(), id);
    ui.invoke_open_confirm(id.0 as i32, name.into());
}

#[cfg(not(target_arch = "wasm32"))]
fn confirm_close(ui: &MainWindow, st: &Rc<RefCell<AppState>>, id: DocId) {
    use rfd::{MessageButtons, MessageDialogResult as R, MessageLevel};
    let name = tab_file_name(&st.borrow(), id);
    let make = || {
        rfd::AsyncMessageDialog::new()
            .set_level(MessageLevel::Warning)
            .set_title("Save changes?")
            .set_description(format!("Do you want to save the changes you made to \"{name}\"?"))
            .set_buttons(MessageButtons::YesNoCancelCustom("Save".into(), "Don't save".into(), "Cancel".into()))
    };
    use slint::winit_030::WinitWindowAccessor;
    let dialog = ui.window().with_winit_window(|w| make().set_parent(w)).unwrap_or_else(make);
    let (weak, st_weak) = (ui.as_weak(), Rc::downgrade(st));
    let spawned = slint::spawn_local(async move {
        let res = dialog.show().await;
        let (Some(ui), Some(st)) = (weak.upgrade(), st_weak.upgrade()) else { return };
        let choice = match res {
            R::Yes => "save",
            R::Custom(b) if b == "Save" => "save",
            R::No => "discard",
            R::Custom(b) if b == "Don't save" => "discard",
            _ => "cancel",
        };
        confirmed(&ui, &st, id, choice);
    });
    if let Err(e) = spawned {
        eprintln!("cannot show the save dialog: {e}");
        st.borrow_mut().exiting = false;
    }
}

/// Web: downloads `id` under its tab name (Save As asks for the name first, through `open-prompt`).
#[cfg(target_arch = "wasm32")]
fn save_doc(st: &Rc<RefCell<AppState>>, id: DocId, _save_as: bool, then_close: bool) {
    let Some(path) = st.borrow().tabs.tabs.iter().find(|t| t.doc.id == id).map(|t| t.doc.path.clone()) else { return };
    send(st, Request::Save { id, path, then_close });
}

/// Saves `id` to its own file, or asks where (Save As, or a document without a file on disk).
#[cfg(not(target_arch = "wasm32"))]
fn save_doc(st: &Rc<RefCell<AppState>>, id: DocId, save_as: bool, then_close: bool) {
    let Some(path) = st.borrow().tabs.tabs.iter().find(|t| t.doc.id == id).map(|t| t.doc.path.clone()) else { return };
    if !save_as && path.is_absolute() {
        return send(st, Request::Save { id, path, then_close });
    }
    let mut dialog = rfd::AsyncFileDialog::new().add_filter("PDF", &["pdf"]);
    if let Some(n) = path.file_name() {
        dialog = dialog.set_file_name(n.to_string_lossy());
    }
    if let Some(d) = path.parent().filter(|d| d.is_absolute()) {
        dialog = dialog.set_directory(d);
    }
    let weak = Rc::downgrade(st);
    let spawned = slint::spawn_local(async move {
        let f = dialog.save_file().await;
        let Some(st) = weak.upgrade() else { return };
        match f {
            Some(f) => send(&st, Request::Save { id, path: f.path().to_path_buf(), then_close }),
            None => st.borrow_mut().exiting = false,
        }
    });
    if let Err(e) = spawned {
        eprintln!("cannot show the save dialog: {e}");
        st.borrow_mut().exiting = false;
    }
}

/// Sends an Edit/Undo/Redo unless one for the same document is still on its way.
/// Returns false when one is pending (or there is no worker) and nothing was sent.
fn send_edit(st: &RefCell<AppState>, r: Request) -> bool {
    let id = match &r {
        Request::Edit(id, _) | Request::Undo(id) | Request::Redo(id) => *id,
        _ => unreachable!("send_edit takes Edit/Undo/Redo only"),
    };
    let s = &mut *st.borrow_mut();
    let Some(w) = &s.worker else { return false };
    if !s.pending_edit.insert(id) {
        return false;
    }
    w.send(r);
    true
}

/// Page edits, save and undo for the active tab.
fn edit_command(ui: &MainWindow, st: &Rc<RefCell<AppState>>, a: crate::commands::Action) {
    use crate::{commands::Action::*, organize::insert_at};
    #[cfg(not(target_arch = "wasm32"))]
    use crate::save::extract_name;
    use pdf_core::EditOp;
    if ui.get_show_home() {
        return;
    }
    let Some((id, n, page, path)) =
        st.borrow().tabs.active_tab().map(|t| (t.doc.id, t.doc.page_count, t.page, t.doc.path.clone()))
    else {
        return;
    };
    // Organize acts on its selection; the viewer on the current page
    let pages = if ui.get_organize_open() { st.borrow().page_sel.pages() } else { vec![page] };
    let need_pages = || {
        if pages.is_empty() {
            ui.invoke_show_toast("Select pages first".into());
        }
        !pages.is_empty()
    };
    #[cfg(not(target_arch = "wasm32"))]
    let spawn = |f: std::pin::Pin<Box<dyn std::future::Future<Output = ()>>>| {
        if let Err(e) = slint::spawn_local(f) {
            eprintln!("cannot show the file dialog: {e}");
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    let weak = Rc::downgrade(st);
    if matches!(a, Save | SaveAs) {
        commit_field(ui, st); // the typed value goes to the worker before the Save request (it answers in order)
    }
    match a {
        // a field op queued behind an edit in flight would reach the worker after the Save: the file would miss it
        Save | SaveAs if st.borrow().field_queue.waiting(id) => {
            ui.invoke_show_toast("Please wait…".into());
        }
        RotatePagesCw | RotatePagesCcw | DeletePages | InsertPages | Undo | Redo if st.borrow().pending_edit.contains(&id) => {
            ui.invoke_show_toast("Please wait…".into());
        }
        RotatePagesCw | RotatePagesCcw if need_pages() => {
            let quarter_turns = if a == RotatePagesCw { 1 } else { -1 };
            send_edit(st, Request::Edit(id, EditOp::RotatePages { pages, quarter_turns }));
        }
        DeletePages if need_pages() => {
            send_edit(st, Request::Edit(id, EditOp::DeletePages { pages }));
        }
        #[cfg(target_arch = "wasm32")]
        InsertPages => {
            st.borrow_mut().pending_insert = Some((id, insert_at(&pages, n)));
            crate::web::pick_file("insert");
        }
        #[cfg(target_arch = "wasm32")]
        ExtractPages if need_pages() => {
            let _ = path; // web: the download is named after the tab
            send(st, Request::Export { id, pages, split: false, dir_or_path: PathBuf::new() });
        }
        #[cfg(not(target_arch = "wasm32"))]
        InsertPages => {
            let (at, ui_weak) = (insert_at(&pages, n), ui.as_weak());
            spawn(Box::pin(async move {
                let Some(f) = rfd::AsyncFileDialog::new().add_filter("PDF", &["pdf"]).pick_file().await else { return };
                let (Some(st), Some(ui)) = (weak.upgrade(), ui_weak.upgrade()) else { return };
                match std::fs::read(f.path()) {
                    Ok(bytes) => {
                        if !send_edit(&st, Request::Edit(id, EditOp::InsertFromBytes { at, bytes, password: None })) {
                            ui.invoke_show_toast("Please wait…".into());
                        }
                    }
                    Err(e) => ui.invoke_show_toast(format!("Couldn't read {}: {e}", f.file_name()).into()),
                }
            }));
        }
        #[cfg(not(target_arch = "wasm32"))]
        ExtractPages if need_pages() => {
            let mut dialog = rfd::AsyncFileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(extract_name(&path));
            if let Some(d) = path.parent().filter(|d| d.is_absolute()) {
                dialog = dialog.set_directory(d);
            }
            spawn(Box::pin(async move {
                let Some(f) = dialog.save_file().await else { return };
                if let Some(st) = weak.upgrade() {
                    send(&st, Request::Export { id, pages, split: false, dir_or_path: f.path().to_path_buf() });
                }
            }));
        }
        SplitPages => {
            // a part starts at each selected page (page 1 always starts one)
            if !pages.iter().any(|&p| p > 0) {
                ui.invoke_show_toast("Select the pages where new parts start".into());
                return;
            }
            let starts = pages;
            #[cfg(target_arch = "wasm32")]
            send(st, Request::Export { id, pages: starts, split: true, dir_or_path: PathBuf::new() });
            #[cfg(not(target_arch = "wasm32"))]
            {
                let mut dialog = rfd::AsyncFileDialog::new();
                if let Some(d) = path.parent().filter(|d| d.is_absolute()) {
                    dialog = dialog.set_directory(d);
                }
                spawn(Box::pin(async move {
                    let Some(dir) = dialog.pick_folder().await else { return };
                    if let Some(st) = weak.upgrade() {
                        send(&st, Request::Export { id, pages: starts, split: true, dir_or_path: dir.path().to_path_buf() });
                    }
                }));
            }
        }
        Save => save_doc(st, id, false, false),
        // web: no save dialog; the name is asked in the page and comes back through `prompt-done`
        #[cfg(target_arch = "wasm32")]
        SaveAs => {
            let name = tab_file_name(&st.borrow(), id);
            ui.invoke_open_prompt(format!("save-as:{}", id.0).into(), "Save as".into(), name.into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        SaveAs => save_doc(st, id, true, false),
        Undo => {
            send_edit(st, Request::Undo(id));
        }
        Redo => {
            send_edit(st, Request::Redo(id));
        }
        _ => {}
    }
}

/// Scrolls the current search hit into view (a third down the viewport) and redraws the highlights.
fn show_hit(ui: &MainWindow, st: &Rc<RefCell<AppState>>) {
    {
        let s = &mut *st.borrow_mut();
        s.hl_gen += 1;
        if let Some((p, r)) = s.search.current_hit() {
            s.tabs.apply(TabAction::SetPage(p));
            if let Some(t) = s.tabs.active_tab() {
                let l = layout_of(t, s.vw, s.vh);
                if let (Some(q), Some(&size)) = (l.placed.iter().find(|q| q.index == p), t.doc.pages.get(p as usize)) {
                    let r = rotate_rect(r, size, t.rotation);
                    let y = q.y + r.y * PX_PER_PT * zoom_of(t, s.vw, s.vh) - s.vh / 3.0;
                    s.scroll_y = y.clamp(0.0, (l.content_h - s.vh).max(0.0));
                    s.jump_target = Some(s.scroll_y);
                    s.jump_page = None; // a search jump replaces the page jump
                    ui.set_scroll_y(s.scroll_y);
                }
            }
        }
    }
    refresh(ui, st);
}

fn search_query_changed(ui: &MainWindow, st: &Rc<RefCell<AppState>>, q: String) {
    let mut s = st.borrow_mut();
    let doc = s.tabs.active_tab().map(|t| t.doc.id);
    s.search_query = q.clone();
    if q.trim().is_empty() || doc.is_none() {
        clear_search(&mut s);
        update_search_status(ui, &s);
        drop(s);
        refresh(ui, st);
        return;
    }
    s.search_doc = doc;
    let w = Rc::downgrade(st);
    s.search_timer.start(TimerMode::SingleShot, SEARCH_DEBOUNCE, move || {
        let Some(st) = w.upgrade() else { return };
        let s = st.borrow();
        if let (Some(w), Some(d)) = (&s.worker, s.search_doc) {
            w.send(Request::Search(d, q.clone()));
        }
    });
}

/// Whether the worker's current list of `doc` has (page, index); false while it is being listed again after an edit.
fn listed(s: &AppState, doc: DocId, page: u16, index: u32) -> bool {
    s.annots.get(&doc).is_some_and(|v| v.iter().any(|a| a.page == page && a.index == index))
}

/// Sends a new annotation by the Settings author, or says "Please wait…" while an edit is on its way.
fn add_annot(ui: &MainWindow, st: &RefCell<AppState>, doc: DocId, page: u16, annot: NewAnnot) {
    let op = EditOp::AddAnnot { page, annot, author: crate::settings::load().author, when_ms: home::now_ms() };
    edit_annot(ui, st, doc, op);
}

fn edit_annot(ui: &MainWindow, st: &RefCell<AppState>, doc: DocId, op: EditOp) {
    if !send_edit(st, Request::Edit(doc, op)) {
        ui.invoke_show_toast("Please wait…".into());
    }
}

/// Ends the open field: typed text that changed is committed (Enter, a click elsewhere, another field).
fn commit_field(ui: &MainWindow, st: &RefCell<AppState>) {
    let Some((doc, f, editing)) = st.borrow_mut().field_open.take() else { return };
    ui.set_field_mode(0);
    if let Some(value) = on_switch(editing) {
        edit_field(ui, st, doc, &f, value);
    }
}

/// Sends a field edit, or queues it behind the document's edit in flight (sent when that one is answered).
fn edit_field(ui: &MainWindow, st: &RefCell<AppState>, doc: DocId, f: &FieldInfo, value: pdf_core::FieldValue) {
    let op = EditOp::SetField { page: f.page, index: f.index, name: f.name.clone(), export: f.export.clone(), value };
    let now = {
        let s = &mut *st.borrow_mut();
        let busy = s.pending_edit.contains(&doc);
        s.field_queue.push(doc, op, busy)
    };
    if let Some(op) = now {
        edit_annot(ui, st, doc, op);
    }
}

/// Opens `doc`'s field `k` (after committing the open one): toggles at once, text and choices get an editor on the page.
fn open_field(ui: &MainWindow, st: &Rc<RefCell<AppState>>, doc: DocId, k: usize) {
    commit_field(ui, st);
    let Some(f) = st.borrow().fields.get(&doc).and_then(|v| v.get(k)).cloned() else { return };
    match click(&f) {
        Click::ReadOnly => ui.invoke_show_toast("This field is read-only".into()),
        Click::Ignore => {}
        Click::Set(value) => edit_field(ui, st, doc, &f, value),
        Click::Type => {
            let value = f.value.clone();
            st.borrow_mut().field_open = Some((doc, f, Some(Editing { field: k, original: value.clone(), text: value.clone() })));
            refresh(ui, st); // shows the editor before it takes the focus
            ui.invoke_start_field_edit(value.into());
        }
        Click::Choose => {
            let options: Vec<slint::SharedString> = f.options.iter().map(Into::into).collect();
            ui.set_field_options(ModelRc::new(VecModel::from(options)));
            st.borrow_mut().field_open = Some((doc, f, None));
            refresh(ui, st);
        }
    }
}

fn color_at(i: i32) -> pdf_core::Rgb {
    COLORS[(i.max(0) as usize).min(COLORS.len() - 1)]
}

/// Top-left of `page` in content px (before the view's centring).
fn page_origin(s: &AppState, page: u16) -> (f32, f32) {
    let Some(t) = s.tabs.active_tab() else { return (0.0, 0.0) };
    let l = layout_of(t, s.vw, s.vh);
    l.placed.iter().find(|p| p.index == page).map_or((0.0, 0.0), |p| (p.x, p.y))
}

/// Pointer down with Comment, Stamp, Pen or Draw (`x`, `y`: page-local px).
fn annot_down(ui: &MainWindow, st: &RefCell<AppState>, tool: &str, page: i32, x: f32, y: f32) {
    let Some((doc, i, p)) = page_point(&st.borrow(), page, x, y) else { return };
    match tool {
        "comment" => {
            let o = page_origin(&st.borrow(), i);
            st.borrow_mut().annot_pending = Some((doc, i, Pending::Note(p)));
            ui.invoke_open_annot_editor(o.0 + x, o.1 + y, "".into());
        }
        "stamp" => {
            let (label, color) = STAMPS[(ui.get_stamp_index().max(0) as usize).min(STAMPS.len() - 1)];
            add_annot(ui, st, doc, i, NewAnnot::Stamp { at: p, label: label.into(), color });
        }
        _ => st.borrow_mut().stroke = Some(Stroke { doc, page: i, px: vec![(x, y)], pt: vec![p] }),
    }
}

/// Adds the pointer to the drag in progress; Pen and Draw also redraw the preview.
fn stroke_move(ui: &MainWindow, s: &mut AppState, page: i32, x: f32, y: f32) {
    let Some((_, i, p)) = page_point(s, page, x, y) else { return };
    let origin = page_origin(s, i);
    let Some(k) = s.stroke.as_mut().filter(|k| k.page == i) else { return };
    k.px.push((x, y));
    k.pt.push(p);
    let tool = ui.get_tool();
    if tool == "pen" || tool == "draw" || tool == "sign" {
        ui.set_preview_path(preview_path(&k.px, origin, tool != "pen").into());
        let text_box = tool == "draw" && ui.get_draw_shape() == "textbox";
        let [r, g, b] = match tool.as_str() {
            "sign" => [0x1B, 0x3A, 0x8C],
            _ => color_at(if text_box { ui.get_text_color() } else { ui.get_ink_color() }),
        };
        ui.set_preview_color(slint::Color::from_rgb_u8(r, g, b));
    }
}

/// Pointer up after a drag with Highlight, Pen or Draw: adds the annotation (a click without a drag adds nothing).
fn annot_up(ui: &MainWindow, st: &Rc<RefCell<AppState>>, k: Stroke) {
    let (Some(&a), Some(&b)) = (k.pt.first(), k.pt.last()) else { return };
    match ui.get_tool().as_str() {
        "highlight" => {
            {
                let mut s = st.borrow_mut();
                s.selection = None;
                s.hl_gen += 1;
            }
            refresh(ui, st);
            if k.pt.len() > 1 {
                let style = match ui.get_markup_style().as_str() {
                    "underline" => MarkupStyle::Underline,
                    "strikeout" => MarkupStyle::StrikeOut,
                    _ => MarkupStyle::Highlight,
                };
                let color = color_at(ui.get_markup_color());
                add_annot(ui, st, k.doc, k.page, NewAnnot::Markup { style, from: a, to: b, color });
            }
        }
        "pen" => {
            let points = thin_points(&k.pt, 1.0);
            if points.len() > 1 {
                add_annot(ui, st, k.doc, k.page, NewAnnot::Ink { points, color: color_at(ui.get_ink_color()) });
            }
        }
        "draw" => {
            let rect = drag_rect(a, b);
            // pdf-core refuses boxes under 4 pt; a click is not a box
            if rect.w < 4.0 || rect.h < 4.0 {
                return;
            }
            if ui.get_draw_shape() == "textbox" {
                let o = page_origin(&st.borrow(), k.page);
                let (pa, pb) = (k.px[0], k.px[k.px.len() - 1]);
                st.borrow_mut().annot_pending = Some((k.doc, k.page, Pending::FreeText(rect)));
                ui.invoke_open_annot_editor(o.0 + pa.0.min(pb.0), o.1 + pa.1.max(pb.1), "".into());
            } else {
                add_annot(ui, st, k.doc, k.page, NewAnnot::Square { rect, color: color_at(ui.get_ink_color()) });
            }
        }
        "sign" => {
            let Some(sig) = st.borrow().signature.clone() else { return };
            let drag = is_drag(k.px[0], k.px[k.px.len() - 1]).then(|| drag_rect(a, b));
            ui.set_sign_armed(false);
            add_annot(ui, st, k.doc, k.page, NewAnnot::Signature { rect: place(aspect(&sig), a, drag), art: art(&sig) });
        }
        _ => {}
    }
}

/// Page point under the pointer: (doc, page, pt in the unrotated displayed page).
fn page_point(s: &AppState, page: i32, x: f32, y: f32) -> Option<(DocId, u16, (f32, f32))> {
    let t = s.tabs.active_tab()?;
    let i = u16::try_from(page).ok()?;
    let size = *t.doc.pages.get(i as usize)?;
    let sc = PX_PER_PT * zoom_of(t, s.vw, s.vh);
    Some((t.doc.id, i, unrotate_point((x / sc, y / sc), size, t.rotation)))
}

fn run_under(s: &AppState, page: i32, x: f32, y: f32) -> Option<(DocId, u16, usize)> {
    let (d, i, p) = page_point(s, page, x, y)?;
    run_at(s.text.get(&(d, i))?.as_ref()?, p).map(|r| (d, i, r))
}

fn copy_selection(st: &AppState) -> bool {
    let Some((d, page, a, b)) = st.selection else { return false };
    let Some(Some(runs)) = st.text.get(&(d, page)) else { return false };
    let text = selected_text(runs, a, b);
    #[cfg(not(target_arch = "wasm32"))]
    if let Err(e) = arboard::Clipboard::new().and_then(|mut c| c.set_text(text)) {
        eprintln!("cannot copy to the clipboard: {e}");
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(w) = web_sys::window() {
        let _ = w.navigator().clipboard().write_text(&text); // promise: the browser reports failures itself
    }
    true
}

/// Changes the active tab, keeping the viewport centre when the zoom moves.
fn act(ui: &MainWindow, st: &Rc<RefCell<AppState>>, f: impl FnOnce(&AppState) -> Option<TabAction>, keep_centre: bool) {
    {
        let mut s = st.borrow_mut();
        let Some(a) = f(&s) else { return };
        if keep_centre && s.content_h > 0.0 {
            s.anchor = Some((s.scroll_y + s.vh / 2.0) / s.content_h);
        }
        s.tabs.apply(a);
    }
    refresh(ui, st);
}

fn goto_page(ui: &MainWindow, st: &Rc<RefCell<AppState>>, page: i64) {
    {
        let mut s = st.borrow_mut();
        let Some(t) = s.tabs.active_tab() else { return };
        let p = page.clamp(0, t.doc.page_count.saturating_sub(1) as i64) as u16;
        s.tabs.apply(TabAction::SetPage(p));
        let t = s.tabs.active_tab().expect("checked above");
        let l = layout_of(t, s.vw, s.vh);
        s.scroll_y = scroll_for_page(&l, p, s.vh);
        s.jump_target = Some(s.scroll_y);
        s.jump_page = Some(p);
        ui.set_scroll_y(s.scroll_y);
    }
    refresh(ui, st);
}

fn current_zoom(s: &AppState) -> Option<f32> {
    s.tabs.active_tab().map(|t| zoom_of(t, s.vw, s.vh))
}

fn current_page(st: &Rc<RefCell<AppState>>) -> Option<(i64, i64)> {
    st.borrow().tabs.active_tab().map(|t| (t.page as i64, t.doc.page_count as i64))
}

pub fn pdfium_dir() -> PathBuf {
    std::env::var_os("PDFIUM_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../vendor/pdfium").join(pdf_core::platform_dir()))
}

/// Web: opens a file the browser handed over (no filesystem). No-op before `setup`.
pub fn open_bytes(name: String, bytes: Vec<u8>) {
    let Some(st) = STATE.with(|s| s.borrow().clone()) else { return };
    send_bytes(&mut st.borrow_mut(), name, bytes);
}

fn send_bytes(s: &mut AppState, name: String, bytes: Vec<u8>) {
    let Some(w) = &s.worker else { return };
    // shortcut: one pending open; a second open before the first answers is not stored, fine for one-at-a-time use
    #[cfg(target_arch = "wasm32")]
    {
        s.pending_bytes = Some((name.clone(), bytes.clone()));
    }
    w.send(Request::OpenBytes { name, bytes, password: None });
}

/// Web: the recent list from IndexedDB (JSON from `myOfficeRecent.publish` in index.html). No-op before `setup`.
#[cfg(target_arch = "wasm32")]
pub fn set_recent_web(ui: &MainWindow, json: String) {
    let Some(st) = STATE.with(|s| s.borrow().clone()) else { return };
    let mut s = st.borrow_mut();
    s.web_recent = home::parse_web_recent(&json);
    refresh_recent(ui, &s);
}

/// Web: the file picked for a pending Insert (index.html's `<input id="insert">`). Dropped if its tab closed.
#[cfg(target_arch = "wasm32")]
pub fn insert_bytes(ui: &MainWindow, bytes: Vec<u8>) {
    let Some(st) = STATE.with(|s| s.borrow().clone()) else { return };
    let Some((id, at)) = st.borrow_mut().pending_insert.take() else { return };
    if !st.borrow().tabs.tabs.iter().any(|t| t.doc.id == id) {
        return;
    }
    let edit = Request::Edit(id, pdf_core::EditOp::InsertFromBytes { at, bytes, password: None });
    if !send_edit(&st, edit) {
        ui.invoke_show_toast("Please wait…".into());
    }
}

// --- Combine files: the dialog's list lives here; Slint only sees the names ---

fn refresh_combine(ui: &MainWindow, s: &AppState) {
    let names: Vec<slint::SharedString> = s.combine_files.iter().map(|(n, _)| n.into()).collect();
    ui.set_combine_names(ModelRc::new(VecModel::from(names)));
}

fn open_combine(ui: &MainWindow, st: &Rc<RefCell<AppState>>) {
    if ui.get_combine_busy() {
        return;
    }
    st.borrow_mut().combine_files.clear(); // files picked after an earlier Cancel
    refresh_combine(ui, &st.borrow());
    ui.invoke_open_combine();
    pick_combine(ui);
}

/// Adds the picked PDFs to the end of the Combine list.
fn pick_combine(_ui: &MainWindow) {
    #[cfg(target_arch = "wasm32")]
    crate::web::pick_file("combine");
    #[cfg(not(target_arch = "wasm32"))]
    {
        let ui = _ui.as_weak();
        let spawned = slint::spawn_local(async move {
            let Some(files) = rfd::AsyncFileDialog::new().add_filter("PDF", &["pdf"]).pick_files().await else { return };
            let Some(ui) = ui.upgrade() else { return };
            for f in files {
                match std::fs::read(f.path()) {
                    Ok(bytes) => combine_add(&ui, f.file_name(), bytes),
                    Err(_) => ui.invoke_show_toast(format!("Couldn't read \"{}\"", f.file_name()).into()),
                }
            }
        });
        if let Err(e) = spawned {
            eprintln!("cannot show the open dialog: {e}");
        }
    }
}

/// A file for the Combine list (desktop picker, or web's `<input id="combine">`). No-op before `setup`.
pub fn combine_add(ui: &MainWindow, name: String, bytes: Vec<u8>) {
    let Some(st) = STATE.with(|s| s.borrow().clone()) else { return };
    let mut s = st.borrow_mut();
    s.combine_files.push((name, bytes));
    refresh_combine(ui, &s);
}

fn wire_combine(ui: &MainWindow, st: &Rc<RefCell<AppState>>) {
    ui.on_combine_move({
        let (w, st) = (ui.as_weak(), st.clone());
        move |i, d| {
            if w.unwrap().get_combine_busy() {
                return;
            }
            let mut s = st.borrow_mut();
            let (i, j) = (i as usize, (i + d) as usize); // a negative index wraps to huge: out of range
            if i < s.combine_files.len() && j < s.combine_files.len() {
                s.combine_files.swap(i, j);
            }
            refresh_combine(&w.unwrap(), &s);
        }
    });
    ui.on_combine_remove({
        let (w, st) = (ui.as_weak(), st.clone());
        move |i| {
            if w.unwrap().get_combine_busy() {
                return;
            }
            let mut s = st.borrow_mut();
            if (i as usize) < s.combine_files.len() {
                s.combine_files.remove(i as usize);
            }
            refresh_combine(&w.unwrap(), &s);
        }
    });
    ui.on_combine_add({
        let w = ui.as_weak();
        move || {
            let ui = w.unwrap();
            if !ui.get_combine_busy() {
                pick_combine(&ui);
            }
        }
    });
    ui.on_combine_run({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let ui = w.unwrap();
            let files = st.borrow().combine_files.clone();
            if ui.get_combine_busy() || files.len() < 2 {
                return;
            }
            ui.set_combine_busy(true);
            send(&st, Request::Combine(files));
        }
    });
    ui.on_combine_cancel({
        let (w, st) = (ui.as_weak(), st.clone());
        move || {
            let ui = w.unwrap();
            // a running Combine would open its result anyway; the dialog waits for it
            if ui.get_combine_busy() {
                return;
            }
            st.borrow_mut().combine_files.clear();
            refresh_combine(&ui, &st.borrow());
            ui.invoke_close_combine();
        }
    });
}

/// Success opens the new unsaved document in a tab, like Open; failure keeps the list so the bad file can go.
fn combined(ui: &MainWindow, st: &Rc<RefCell<AppState>>, res: Result<DocInfo, pdf_core::CoreError>) {
    ui.set_combine_busy(false);
    match res {
        Ok(info) => {
            {
                let mut s = st.borrow_mut();
                s.combine_files.clear();
                set_dirty(&mut s, info.id, true);
                refresh_combine(ui, &s);
            }
            ui.invoke_close_combine();
            handle_response(ui, st, Response::Opened(Ok(info), PathBuf::new()));
        }
        Err(e) => {
            let m = match e {
                pdf_core::CoreError::InvalidEdit(m) => m,
                e => e.to_string(),
            };
            ui.invoke_show_toast(format!("Couldn't combine: {m}").into());
        }
    }
}

/// Runs a command-registry id through the same handlers the UI and shortcuts use.
fn run_command(ui: &MainWindow, st: &Rc<RefCell<AppState>>, id: &str) {
    use crate::commands::{action, find, Action::*};
    let toast = |t: &str| ui.invoke_show_toast(format!("{t} — coming soon").into());
    let Some(a) = action(id) else {
        return toast(find(id).map_or(id, |c| c.title));
    };
    let fit = |f| act(ui, st, |_| Some(TabAction::SetFit(f)), true);
    let view = |m: &str| ui.invoke_mode_set(m.into());
    let page = |f: &dyn Fn(i64, i64, ViewMode) -> i64| {
        if let Some((p, n)) = current_page(st) {
            let mode = st.borrow().tabs.active_tab().map_or(ViewMode::Continuous, |t| t.mode);
            goto_page(ui, st, f(p, n, mode));
        }
    };
    match a {
        Open if ui.get_engine_ready() => ui.invoke_open_clicked(),
        Open => {}
        Home => ui.invoke_go_home(),
        ZoomIn => ui.invoke_zoom_in(),
        ZoomOut => ui.invoke_zoom_out(),
        ZoomReset => act(ui, st, |_| Some(TabAction::SetZoom(1.0)), true),
        FitWidth => fit(Fit::Width),
        FitPage => fit(Fit::Page),
        Rotate => ui.invoke_rotate(),
        ViewSingle => view("single"),
        ViewContinuous => view("continuous"),
        ViewTwoPage => view("two-page"),
        PageFirst => page(&|_, _, _| 0),
        PagePrev => page(&|p, _, m| step_page(p as u16, m, -1)),
        PageNext => page(&|p, _, m| step_page(p as u16, m, 1)),
        PageLast => page(&|_, n, _| n - 1),
        SearchText => ui.invoke_open_search(),
        ThemeLight => ui.set_theme("light".into()),
        ThemeDark => ui.set_theme("dark".into()),
        ThemeSystem => ui.set_theme("system".into()),
        CloseTab => {
            let id = st.borrow().tabs.active;
            if let Some(id) = id {
                close_tab(ui, st, id);
            }
        }
        RotatePagesCw | RotatePagesCcw | DeletePages | InsertPages | ExtractPages | SplitPages | Save | SaveAs | Undo
        | Redo => edit_command(ui, st, a),
        NextTab => {
            switch_tab(ui, st, TabAction::NextTab);
            ui.set_show_home(st.borrow().tabs.active.is_none());
        }
        ThemeToggle => ui.invoke_toggle_theme(),
        Info => {
            let text = st.borrow().tabs.active_tab().map(|t| info_text(&t.doc));
            match text {
                Some(t) if !ui.get_show_home() => {
                    ui.set_info_text(t.into());
                    ui.invoke_open_info();
                }
                _ => toast("Document properties"),
            }
        }
        Palette if !ui.get_show_home() => {
            set_palette(ui, "");
            ui.invoke_open_palette();
        }
        Organize if !ui.get_show_home() && st.borrow().tabs.active_tab().is_some() => {
            ui.set_organize_open(true);
            refresh(ui, st);
        }
        Palette | Organize => toast(find(id).map_or(id, |c| c.title)),
        Combine if ui.get_engine_ready() => open_combine(ui, st),
        Combine => {}
        Protect if ui.get_engine_ready() => {
            commit_field(ui, st); // the copy is made from the worker's document: a typed value must reach it first
            let waiting = { let s = st.borrow(); s.tabs.active.is_some_and(|d| s.field_queue.waiting(d)) };
            if waiting {
                ui.invoke_show_toast("Please wait…".into());
            } else {
                crate::protect_tool::open(ui, st);
            }
        }
        Protect => {}
        AnnotComment => annot_tool(ui, "comment"),
        AnnotHighlight => annot_tool(ui, "highlight"),
        AnnotPen => annot_tool(ui, "pen"),
        AnnotDraw => annot_tool(ui, "draw"),
        AddStamp => annot_tool(ui, "stamp"),
        FillSign => annot_tool(ui, "sign"),
        AddComments => {
            annot_tool(ui, "comment");
            ui.set_right_panel("comments".into());
        }
        // a turn later: the Menu popup closes after this and would take the prompt's focus
        Author => {
            let weak = ui.as_weak();
            Timer::single_shot(Duration::ZERO, move || {
                if let Some(ui) = weak.upgrade() {
                    ui.invoke_open_prompt("author".into(), "Author name".into(), crate::settings::load().author.into());
                }
            });
        }
    }
}

/// Opens "Create signature" with an empty canvas.
fn open_sign(ui: &MainWindow, st: &RefCell<AppState>) {
    st.borrow_mut().sign_ink.clear();
    set_sign_ink(ui, &st.borrow());
    ui.invoke_open_sign();
}

fn set_sign_ink(ui: &MainWindow, s: &AppState) {
    let paths: Vec<String> = s.sign_ink.iter().filter(|k| k.len() > 1).map(|k| preview_path(k, (0.0, 0.0), false)).collect();
    ui.set_sign_ink(paths.join(" ").trim().into());
}

/// Picks an annotation tool; Read mode has no tools, so it is left for All tools (as opening a panel does).
fn annot_tool(ui: &MainWindow, tool: &str) {
    if ui.get_mode() == "read" {
        ui.set_mode("all".into());
        ui.invoke_mode_changed("all".into());
    }
    ui.set_tool(tool.into());
}

/// Loads the settings, changes one field and saves them (so theme and author never overwrite each other).
fn update_settings(f: impl FnOnce(&mut crate::settings::Settings)) {
    let mut s = crate::settings::load();
    f(&mut s);
    if let Err(e) = crate::settings::save(&s) {
        eprintln!("cannot save settings: {e}");
    }
}

/// Wires callbacks and the worker; opens `file` (from the command line) if given.
pub fn setup(ui: &MainWindow, file: Option<PathBuf>) {
    let weak = ui.as_weak();
    let worker = Worker::spawn(pdfium_dir(), move |r| {
        let _ = weak.upgrade_in_event_loop(move |ui| {
            if let Some(st) = STATE.with(|s| s.borrow().clone()) {
                handle_response(&ui, &st, r);
            }
        });
    })
    .map_err(|e| eprintln!("cannot load PDFium: {e}"))
    .ok();
    let st = Rc::new(RefCell::new(AppState::new(worker)));
    STATE.with(|s| *s.borrow_mut() = Some(st.clone()));
    {
        let s = st.borrow();
        ui.set_thumbs(ModelRc::from(s.thumbs.clone()));
        ui.set_grid(ModelRc::from(s.grid.clone()));
        ui.set_outline(ModelRc::from(s.outline_rows.clone()));
    }

    macro_rules! on {
        ($setter:ident, |$ui:ident, $st:ident $(, $arg:ident)*| $body:expr) => {{
            let (w, s) = (ui.as_weak(), st.clone());
            ui.$setter(move |$($arg),*| {
                let ($ui, $st) = (w.unwrap(), &s);
                $body
            });
        }};
    }

    on!(on_viewport_changed, |ui, st, y, vw, vh| {
        let rejump = {
            let mut s = st.borrow_mut();
            let resized = (s.vw, s.vh) != (vw, vh);
            (s.scroll_y, s.vw, s.vh) = (y, vw, vh);
            s.jump_page.filter(|_| resized)
        };
        match rejump {
            Some(p) => goto_page(&ui, st, p as i64),
            None => refresh(&ui, st),
        }
    });
    on!(on_zoom_in, |ui, st| act(&ui, st, |s| current_zoom(s).map(|z| TabAction::SetZoom(next_zoom(z, 1))), true));
    on!(on_zoom_out, |ui, st| act(&ui, st, |s| current_zoom(s).map(|z| TabAction::SetZoom(next_zoom(z, -1))), true));
    on!(on_rotate, |ui, st| act(&ui, st, |_| Some(TabAction::Rotate), true));
    on!(on_mode_set, |ui, st, m| {
        let m = match m.as_str() {
            "single" => ViewMode::Single,
            "two-page" => ViewMode::TwoPage,
            _ => ViewMode::Continuous,
        };
        let p = current_page(st).map_or(0, |(p, _)| p);
        act(&ui, st, |_| Some(TabAction::SetMode(m)), false);
        goto_page(&ui, st, p);
    });
    on!(on_mode_changed, |ui, st, m| {
        if m == "read" {
            ui.set_tool("select".into()); // Read hides the tool strip: no tool may stay active
        }
        set_tools(&ui, &m);
        let p = current_page(st).map_or(0, |(p, _)| p);
        act(&ui, st, |_| Some(read_step(&ui)), false);
        goto_page(&ui, st, p);
    });
    on!(on_goto_page, |ui, st, n| goto_page(&ui, st, n as i64 - 1));
    on!(on_navigate, |ui, st, p| goto_page(&ui, st, p as i64));
    on!(on_toggle_outline, |_ui, st, row| toggle_outline(&mut st.borrow_mut(), row as usize));
    on!(on_thumbs_viewport_changed, |ui, st| refresh(&ui, st));
    on!(on_grid_viewport_changed, |ui, st, y, w, h| {
        st.borrow_mut().grid_view = (y, w, h);
        refresh(&ui, st);
    });
    on!(on_grid_click, |ui, st, i, toggle, range| {
        let mut s = st.borrow_mut();
        let old = s.page_sel.pages();
        s.page_sel.click(i as u16, toggle, range);
        let new = s.page_sel.pages();
        for p in old.iter().chain(&new) {
            if let Some(mut r) = s.grid.row_data(*p as usize) {
                r.selected = new.contains(p);
                s.grid.set_row_data(*p as usize, r);
            }
        }
        ui.set_selected_count(new.len() as i32);
    });
    on!(on_grid_open, |ui, st, i| goto_page(&ui, st, i as i64));
    on!(on_pointer_down, |ui, st, page, x, y| {
        commit_field(&ui, st);
        let tool = ui.get_tool();
        // fields open with Select (and in Read mode, which keeps Select) and unarmed Fill & Sign; a field click starts no
        // text selection
        if opens_fields(&tool, ui.get_sign_armed()) {
            let hit = {
                let s = st.borrow();
                page_point(&s, page, x, y).and_then(|(d, i, p)| field_at(s.fields.get(&d)?, i, p).map(|k| (d, k)))
            };
            if let Some((doc, k)) = hit {
                return open_field(&ui, st, doc, k);
            }
        }
        if matches!(tool.as_str(), "comment" | "stamp" | "pen" | "draw") || (tool == "sign" && ui.get_sign_armed()) {
            return annot_down(&ui, st, &tool, page, x, y);
        }
        if tool == "sign" {
            return; // nothing armed: a click outside a field does nothing
        }
        if tool == "select" {
            // Read mode views only: annotations are not picked there
            let (hit, over_text) = {
                let s = st.borrow();
                let hit = page_point(&s, page, x, y).filter(|_| ui.get_mode() != "read").and_then(|(d, i, p)| {
                    let a = s.annots.get(&d)?;
                    annot_at(a, i, p).map(|k| (d, i, a[k].index))
                });
                (hit, run_under(&s, page, x, y).is_some())
            };
            if hit.is_some() && !over_text {
                {
                    let mut s = st.borrow_mut();
                    s.selection = None; // an annotation, not text, is selected
                    s.dragging = false;
                }
                return select_annot(&ui, st, hit);
            }
            // over text the press may start a text selection: the annotation is picked on release if it was a click
            st.borrow_mut().annot_click = hit.map(|h| (h, (x, y)));
            select_annot(&ui, st, None);
        }
        {
            let mut s = st.borrow_mut();
            if tool == "highlight" {
                s.stroke = page_point(&s, page, x, y).map(|(doc, i, p)| Stroke { doc, page: i, px: vec![(x, y)], pt: vec![p] });
            }
            let sel = run_under(&s, page, x, y).map(|(d, i, r)| (d, i, r, r));
            s.dragging = true;
            if sel == s.selection {
                return;
            }
            s.selection = sel;
            s.hl_gen += 1;
        }
        refresh(&ui, st);
    });
    on!(on_pointer_move, |ui, st, page, x, y| {
        {
            let s = &mut *st.borrow_mut();
            if s.stroke.is_some() {
                stroke_move(&ui, s, page, x, y);
            }
            if s.annot_click.is_some_and(|(_, at)| is_drag(at, (x, y))) {
                s.annot_click = None; // a text drag, not a click on the annotation
            }
            let hit = run_under(s, page, x, y);
            ui.set_over_text(hit.is_some());
            // the page where the drag started grabs the pointer, so `page` stays that page
            let (true, Some((d, i, r)), Some(sel)) = (s.dragging && matches!(ui.get_tool().as_str(), "select" | "highlight"), hit, s.selection.as_mut()) else { return };
            if (sel.0, sel.1) != (d, i) || sel.3 == r {
                return;
            }
            sel.3 = r;
            s.hl_gen += 1;
        }
        refresh(&ui, st);
    });
    on!(on_pointer_up, |ui, st| {
        let (stroke, click) = {
            let mut s = st.borrow_mut();
            s.dragging = false;
            let click = s.annot_click.take();
            if click.is_some() {
                s.selection = None; // the click picked the annotation, not the text under it
                s.hl_gen += 1;
            }
            (s.stroke.take(), click)
        };
        ui.set_preview_path("".into());
        if let Some(k) = stroke {
            annot_up(&ui, st, k);
        }
        if let Some((hit, _)) = click {
            select_annot(&ui, st, Some(hit));
        }
    });
    on!(on_field_edited, |_ui, st, text| {
        if let Some((_, _, Some(e))) = st.borrow_mut().field_open.as_mut() {
            e.text = text.into();
        }
    });
    on!(on_field_accepted, |ui, st| commit_field(&ui, st));
    on!(on_field_cancel, |ui, st| {
        st.borrow_mut().field_open = None;
        ui.set_field_mode(0);
    });
    on!(on_field_choose, |ui, st, i| {
        let Some((doc, f, _)) = st.borrow_mut().field_open.take() else { return };
        ui.set_field_mode(0);
        if let Some(o) = f.options.get(i as usize).filter(|o| **o != f.value) {
            edit_field(&ui, st, doc, &f, pdf_core::FieldValue::Choice(o.clone()));
        }
    });
    on!(on_open_field, |ui, st, page, index| {
        let found = {
            let s = st.borrow();
            s.tabs.active.and_then(|d| {
                let k = s.fields.get(&d)?.iter().position(|f| f.page as i32 == page && f.index as i32 == index)?;
                Some((d, k))
            })
        };
        if let Some((doc, k)) = found {
            open_field(&ui, st, doc, k);
        }
    });
    on!(on_form_activate, |ui, st, page, index| {
        goto_page(&ui, st, page as i64);
        let found = {
            let s = st.borrow();
            s.tabs.active.and_then(|d| {
                let k = s.fields.get(&d)?.iter().position(|f| f.page as i32 == page && f.index as i32 == index)?;
                Some((d, k, row_opens_editor(&s.fields[&d][k])))
            })
        };
        let Some((doc, k, opens)) = found else { return };
        commit_field(&ui, st);
        {
            let mut s = st.borrow_mut();
            s.field_mark = Some((doc, page as u16, index as u32));
            s.hl_gen += 1;
        }
        if opens {
            open_field(&ui, st, doc, k);
        } else {
            refresh(&ui, st);
        }
    });
    on!(on_form_clear, |ui, st| {
        let Some(doc) = st.borrow().tabs.active else { return };
        commit_field(&ui, st);
        let now = {
            let s = &mut *st.borrow_mut();
            let busy = s.pending_edit.contains(&doc);
            s.field_queue.push(doc, EditOp::ClearForm, busy)
        };
        if let Some(op) = now {
            edit_annot(&ui, st, doc, op);
        }
    });
    on!(on_fields_banner_closed, |ui, st| {
        {
            let mut s = st.borrow_mut();
            let Some(d) = s.tabs.active else { return };
            s.fields_hidden.insert(d);
            s.hl_gen += 1;
        }
        refresh(&ui, st);
    });
    on!(on_annot_editor_done, |ui, st, ok, text| {
        let pending = st.borrow_mut().annot_pending.take();
        let (true, Some((doc, page, what))) = (ok && !text.trim().is_empty(), pending) else { return };
        // an edit of this document is on its way: keep the text, reopen the editor and let OK be pressed again
        if st.borrow().pending_edit.contains(&doc) {
            st.borrow_mut().annot_pending = Some((doc, page, what));
            ui.invoke_show_toast("Please wait…".into());
            return ui.invoke_reopen_annot_editor(text);
        }
        let text = text.to_string();
        let annot = match what {
            Pending::Note(at) => NewAnnot::Note { at, text, color: COLORS[0] },
            Pending::FreeText(rect) => NewAnnot::FreeText { rect, text, color: color_at(ui.get_text_color()) },
            Pending::Edit(index) => return edit_annot(&ui, st, doc, EditOp::SetAnnotText { page, index, text }),
        };
        add_annot(&ui, st, doc, page, annot);
    });
    on!(on_annot_activate, |ui, st, page, index| {
        let Some(doc) = st.borrow().tabs.active else { return };
        goto_page(&ui, st, page as i64);
        select_annot(&ui, st, Some((doc, page as u16, index as u32)));
    });
    on!(on_annot_delete, |ui, st, page, index| {
        let (page, index) = (page as u16, index as u32);
        let Some(doc) = st.borrow().tabs.active.filter(|d| listed(&st.borrow(), *d, page, index)) else { return };
        edit_annot(&ui, st, doc, EditOp::DeleteAnnot { page, index });
    });
    on!(on_annot_edit, |ui, st, page, index| {
        let (page, index) = (page as u16, index as u32);
        goto_page(&ui, st, page as i64);
        let (x, y, text) = {
            let s = &mut *st.borrow_mut();
            let Some(t) = s.tabs.active_tab() else { return };
            let (doc, rot, size) = (t.doc.id, t.rotation, t.doc.pages.get(page as usize).copied());
            let sc = PX_PER_PT * zoom_of(t, s.vw, s.vh);
            let found = s.annots.get(&doc).and_then(|v| v.iter().find(|a| a.page == page && a.index == index));
            let (Some(a), Some(size)) = (found, size) else { return };
            let r = rotate_rect(a.rect, size, rot);
            let (o, text) = (page_origin(s, page), a.contents.clone());
            s.annot_pending = Some((doc, page, Pending::Edit(index)));
            (o.0 + r.x * sc, o.1 + (r.y + r.h) * sc, text)
        };
        ui.invoke_open_annot_editor(x, y, text.into());
    });
    on!(on_search_query_changed, |ui, st, q| search_query_changed(&ui, st, q.into()));
    on!(on_search_next, |ui, st| {
        st.borrow_mut().search.next();
        show_hit(&ui, st);
    });
    on!(on_search_prev, |ui, st| {
        st.borrow_mut().search.prev();
        show_hit(&ui, st);
    });
    on!(on_search_closed, |ui, st| {
        ui.set_search_query("".into());
        search_query_changed(&ui, st, String::new());
    });
    on!(on_activate_tab, |ui, st, id| {
        switch_tab(&ui, st, TabAction::Activate(DocId(id as u64)));
        ui.set_show_home(false);
    });
    // closing the last tab shows Home (in switch_tab); closing one from Home stays on Home
    on!(on_close_tab, |ui, st, id| close_tab(&ui, st, DocId(id as u64)));
    ui.on_palette_query_changed({
        let weak = ui.as_weak();
        move |q| {
            if let Some(ui) = weak.upgrade() {
                set_palette(&ui, &q);
            }
        }
    });
    on!(on_run_command, |ui, st, id| run_command(&ui, st, &id));
    on!(on_shortcut, |ui, st, key, ctrl, shift| {
        let sc = resolve(&key, ctrl, shift);
        if sc == Some(Shortcut::Open) {
            if !ui.get_engine_ready() {
                return false;
            }
            run_command(&ui, st, "file.open");
            return true;
        }
        if sc == Some(Shortcut::Palette) {
            if ui.get_show_home() {
                return false;
            }
            run_command(&ui, st, "app.palette");
            return true;
        }
        if ui.get_show_home() || current_page(st).is_none() {
            return false;
        }
        let id = match sc {
            Some(Shortcut::ZoomIn) => "view.zoom-in",
            Some(Shortcut::ZoomOut) => "view.zoom-out",
            Some(Shortcut::ZoomReset) => "view.zoom-reset",
            Some(Shortcut::Rotate) => "view.rotate",
            Some(Shortcut::PageNext) => "page.next",
            Some(Shortcut::PagePrev) => "page.prev",
            Some(Shortcut::PageFirst) => "page.first",
            Some(Shortcut::PageLast) => "page.last",
            Some(Shortcut::Find) => "search.text",
            Some(Shortcut::Copy) => return copy_selection(&st.borrow()),
            Some(Shortcut::CloseTab) => "tab.close",
            Some(Shortcut::NextTab) => "tab.next",
            Some(Shortcut::Save) => "file.save",
            Some(Shortcut::SaveAs) => "file.save-as",
            Some(Shortcut::Undo) => "edit.undo",
            Some(Shortcut::Redo) => "edit.redo",
            Some(Shortcut::Delete) => {
                // without a selected annotation (or in Read mode) the key belongs to whoever else wants it
                let sel = st.borrow().annot_sel.filter(|&(d, p, i)| ui.get_mode() != "read" && listed(&st.borrow(), d, p, i));
                let Some((doc, page, index)) = sel else { return false };
                edit_annot(&ui, st, doc, EditOp::DeleteAnnot { page, index });
                return true;
            }
            None if key == "\u{1b}" && st.borrow().field_open.is_some() => {
                st.borrow_mut().field_open = None;
                ui.set_field_mode(0);
                return true;
            }
            None if key == "\u{1b}" && st.borrow().annot_sel.is_some() => {
                select_annot(&ui, st, None);
                return true;
            }
            _ => return false,
        };
        run_command(&ui, st, id);
        true
    });

    ui.set_page_edit_enabled(crate::commands::action("page.delete").is_some());
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (weak, s) = (ui.as_weak(), st.clone());
        ui.window().on_close_requested(move || {
            let Some(ui) = weak.upgrade() else { return slint::CloseRequestResponse::HideWindow };
            if may_quit(&ui, &s) {
                slint::CloseRequestResponse::HideWindow
            } else {
                slint::CloseRequestResponse::KeepWindowShown
            }
        });
    }
    #[cfg(target_os = "macos")]
    {
        let (weak, s) = (ui.as_weak(), st.clone());
        crate::quit_mac::install(move || {
            let Some(ui) = weak.upgrade() else { return true };
            // AppKit asks from inside its event dispatch: answer now, run the dialogs on the next turn
            let Ok(b) = s.try_borrow() else { return false };
            if !b.exiting && b.field_open.is_none() && !b.tabs.tabs.iter().any(|t| unsaved(&b, t.doc.id)) {
                return true;
            }
            drop(b);
            let s = s.clone();
            slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                if !may_quit(&ui, &s) {
                    return; // the exit flow quits once every tab is settled
                }
                let _ = slint::quit_event_loop();
            });
            false
        });
    }
    set_tools(ui, "all");
    ui.set_about_version(env!("CARGO_PKG_VERSION").into());
    ui.set_find_shortcut(crate::commands::shortcut_label("Mod+K", cfg!(target_os = "macos")).into());
    ui.set_theme(crate::settings::load().theme.into());
    ui.on_theme_changed(|t| update_settings(|s| s.theme = t.into()));

    #[cfg(not(target_arch = "wasm32"))]
    {
        on!(on_open_clicked, |_ui, st| {
            let st = Rc::downgrade(st);
            let spawned = slint::spawn_local(async move {
                let Some(f) = rfd::AsyncFileDialog::new().add_filter("PDF", &["pdf"]).pick_file().await else { return };
                if let Some(st) = st.upgrade() {
                    send(&st, Request::Open { path: f.path().to_path_buf(), password: None });
                }
            });
            if let Err(e) = spawned {
                eprintln!("cannot show the open dialog: {e}");
            }
        });
        on!(on_new_pdf, |_ui, st| {
            st.borrow_mut().pending_blank = true;
            send(st, Request::NewBlank);
        });
        on!(on_open_recent, |_ui, st, key| send(st, Request::Open { path: key.as_str().into(), password: None }));
    }
    #[cfg(target_arch = "wasm32")]
    {
        on!(on_open_clicked, |_ui, _st| {
            crate::web::pick_file("file");
        });
        on!(on_new_pdf, |_ui, st| {
            st.borrow_mut().pending_blank = true;
            send(st, Request::NewBlank);
        });
        on!(on_open_recent, |_ui, _st, key| crate::web::recent_open(&key));
    }
    on!(on_prompt_done, |_ui, st, kind, text| {
        if kind == "author" {
            // empty: the default author on the next load
            let author = text.trim().to_string();
            return update_settings(|s| s.author = author);
        }
        // web Save As: "save-as:<DocId>", the tab it was asked for (dropped if that tab closed meanwhile)
        #[cfg(target_arch = "wasm32")]
        if let Some(id) = kind.strip_prefix("save-as:").and_then(|n| n.parse().ok()).map(DocId) {
            if !st.borrow().tabs.tabs.iter().any(|t| t.doc.id == id) {
                return;
            }
            match crate::save::pdf_file_name(&text) {
                Some(name) => send(st, Request::Save { id, path: name.into(), then_close: false }),
                None => _ui.invoke_show_toast("Enter a file name".into()),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (st, _ui);
    });
    st.borrow_mut().signature = crate::settings::load().signature;
    on!(on_sign_clicked, |ui, st| {
        let has = st.borrow().signature.is_some();
        if has {
            ui.set_sign_armed(!ui.get_sign_armed());
        } else {
            open_sign(&ui, st);
        }
    });
    on!(on_change_signature, |ui, st| open_sign(&ui, st));
    on!(on_sign_stroke_down, |ui, st, x, y| {
        st.borrow_mut().sign_ink.push(vec![(x, y)]);
        set_sign_ink(&ui, &st.borrow());
    });
    on!(on_sign_stroke_move, |ui, st, x, y| {
        if let Some(k) = st.borrow_mut().sign_ink.last_mut() {
            k.push((x, y));
        }
        set_sign_ink(&ui, &st.borrow());
    });
    on!(on_sign_clear, |ui, st| {
        st.borrow_mut().sign_ink.clear();
        set_sign_ink(&ui, &st.borrow());
    });
    on!(on_sign_save, |ui, st, tab, text| {
        let sig = match tab.as_str() {
            "type" => Some(text.trim()).filter(|t| !t.is_empty()).map(|t| StoredSignature::Typed { text: t.into() }),
            _ => normalize(&st.borrow().sign_ink.iter().map(|k| thin_points(k, 1.0)).collect::<Vec<_>>()),
        };
        let Some(sig) = sig else { return };
        st.borrow_mut().signature = Some(sig.clone());
        let mut s = crate::settings::load();
        s.signature = Some(sig);
        if let Err(e) = crate::settings::save(&s) {
            ui.invoke_show_toast(format!("Couldn't save the signature: {e}").into());
        }
        ui.set_sign_armed(true);
    });
    on!(on_confirm_done, |ui, st, id, choice| confirmed(&ui, st, DocId(id as u64), &choice));
    wire_combine(ui, &st);
    crate::protect_tool::wire(ui, &st);
    on!(on_recent_query_changed, |ui, st, _q| refresh_recent(&ui, &st.borrow()));

    let s = st.borrow();
    ui.set_engine_ready(s.worker.is_some());
    if s.worker.is_none() {
        ui.set_engine_status("PDF engine not found".into());
    }
    refresh_recent(ui, &s);
    if let (Some(path), Some(w)) = (file, &s.worker) {
        w.send(Request::Open { path, password: None });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf_core::PageSize;

    #[test]
    fn clear_render_state_resets_models() {
        let mut st = AppState::new(None);
        st.thumbs.set_vec(vec![ThumbItem { index: 0, image: Image::default(), loaded: false, active: false }]);
        st.thumbs_for = Some((DocId(1), 4));
        st.grid_for = Some((DocId(1), 4));
        st.clear_render_state();
        assert!(st.thumbs.row_count() == 0 && st.thumbs_for.is_none() && st.grid_for.is_none());
    }

    #[test]
    fn info_text_a4() {
        let d = DocInfo {
            id: DocId(1),
            path: "/x/a.pdf".into(),
            title: None,
            page_count: 3,
            pages: vec![PageSize { width_pt: 595.28, height_pt: 841.89 }],
        };
        let t = info_text(&d);
        assert!(t.contains("a.pdf") && t.contains("3 pages"), "{t}");
        assert!(t.contains("210 × 297 mm") && t.contains("8.27 × 11.69 in"), "{t}");
    }
}
