use crate::{
    layout::{
        compute_layout, fit_zoom, next_zoom, page_after_scroll, render_scale, step_page, visible_pages, Fit, Layout, ViewMode,
        PAGE_GAP, PX_PER_PT,
    },
    page_cache::{PageCache, PageKey, DEFAULT_BUDGET},
    shortcuts::{resolve, Shortcut},
    tabs::{Tab, TabAction, Tabs},
    worker::{Request, Response, Worker},
    sidebar::{flatten_outline, toggle_row},
    MainWindow, OutlineRow, PageItem, ThumbItem,
};
use pdf_core::{DocId, OutlineItem, RenderedPage, Rotation};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, Timer, TimerMode, VecModel};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

const ZOOM_DEBOUNCE: Duration = Duration::from_millis(150);
/// Thumbnail width in logical px (the box in sidebar.slint).
const THUMB_W: f32 = 120.0;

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
    /// Outline per document with its expanded index paths.
    outlines: HashMap<DocId, (Vec<OutlineItem>, HashSet<Vec<usize>>)>,
}

impl AppState {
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
            outlines: HashMap::new(),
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

    let prev = st.tabs.active_tab().map_or(0, |t| t.page);
    let current = page_after_scroll(prev, st.jump_target, st.scroll_y, &l, st.vh);
    if st.jump_target.is_some_and(|t| (t - st.scroll_y).abs() >= 0.5) {
        st.jump_target = None; // the user scrolled away
    }
    st.tabs.apply(TabAction::SetPage(current));
    // one wanted set for both views: set_wanted replaces it, and the main pages render first
    for k in refresh_thumbs(ui, st, current) {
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
    ui.set_content_width(l.content_w);
    ui.set_content_height(l.content_h);
    ui.set_page(current as i32 + 1);
    ui.set_page_count(page_count as i32);
    ui.set_zoom_percent((zoom * 100.0).round() as i32);
    restart_timer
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
            Response::Opened(Ok(info), _) => {
                if let Some(w) = &s.worker {
                    w.send(Request::Outline(info.id));
                }
                s.tabs.apply(TabAction::Open(info));
                s.scroll_y = 0.0;
                ui.set_scroll_y(0.0);
            }
            // shortcut: errors go to stderr until Task 11 adds dialogs/toasts via open_flow
            Response::Opened(Err(e), path) => {
                eprintln!("cannot open {}: {e}", path.display());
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
            _ => return,
        }
    }
    refresh(ui, st);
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
        let y = l.placed.iter().find(|q| q.index == p).map_or(0.0, |q| q.y - PAGE_GAP);
        s.scroll_y = y.clamp(0.0, (l.content_h - s.vh).max(0.0));
        s.jump_target = Some(s.scroll_y);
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
        {
            let mut s = st.borrow_mut();
            (s.scroll_y, s.vw, s.vh) = (y, vw, vh);
        }
        refresh(&ui, st);
    });
    on!(on_zoom_in, |ui, st| act(&ui, st, |s| current_zoom(s).map(|z| TabAction::SetZoom(next_zoom(z, 1))), true));
    on!(on_zoom_out, |ui, st| act(&ui, st, |s| current_zoom(s).map(|z| TabAction::SetZoom(next_zoom(z, -1))), true));
    on!(on_zoom_set, |ui, st, v| {
        let a = match v.as_str() {
            "width" => Some(TabAction::SetFit(Fit::Width)),
            "page" => Some(TabAction::SetFit(Fit::Page)),
            z => z.parse().ok().map(TabAction::SetZoom),
        };
        act(&ui, st, |_| a, true)
    });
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
    on!(on_goto_page, |ui, st, n| goto_page(&ui, st, n as i64 - 1));
    on!(on_navigate, |ui, st, p| goto_page(&ui, st, p as i64));
    on!(on_toggle_outline, |_ui, st, row| toggle_outline(&mut st.borrow_mut(), row as usize));
    on!(on_thumbs_viewport_changed, |ui, st| refresh(&ui, st));
    on!(on_shortcut, |ui, st, key, ctrl, shift| {
        let Some((p, n)) = current_page(st) else { return false };
        let mode = st.borrow().tabs.active_tab().map_or(ViewMode::Continuous, |t| t.mode);
        match resolve(&key, ctrl, shift) {
            Some(Shortcut::ZoomIn) => ui.invoke_zoom_in(),
            Some(Shortcut::ZoomOut) => ui.invoke_zoom_out(),
            Some(Shortcut::ZoomReset) => act(&ui, st, |_| Some(TabAction::SetZoom(1.0)), true),
            Some(Shortcut::Rotate) => ui.invoke_rotate(),
            Some(Shortcut::PageNext) => goto_page(&ui, st, step_page(p as u16, mode, 1)),
            Some(Shortcut::PagePrev) => goto_page(&ui, st, step_page(p as u16, mode, -1)),
            Some(Shortcut::PageFirst) => goto_page(&ui, st, 0),
            Some(Shortcut::PageLast) => goto_page(&ui, st, n - 1),
            // Open/Find/CloseTab/NextTab/Copy arrive with Tasks 9–11.
            _ => return false,
        }
        true
    });

    if let Some(f) = crate::settings::settings_file() {
        ui.set_theme(crate::settings::load_settings(&f).theme.into());
        ui.on_theme_changed(move |t| {
            let s = crate::settings::Settings { theme: t.into() };
            if let Err(e) = crate::settings::save_settings(&f, &s) {
                eprintln!("cannot save settings: {e}");
            }
        });
    }

    let s = st.borrow();
    if let (Some(path), Some(w)) = (file, &s.worker) {
        w.send(Request::Open { path, password: None });
    }
}
