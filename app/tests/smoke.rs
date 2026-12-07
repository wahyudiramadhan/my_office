#[test]
fn main_window_constructs_headless() {
    i_slint_backend_testing::init_no_event_loop();
    let w = my_office::MainWindow::new().unwrap();
    assert_eq!(w.get_app_title(), "My Office — PDF");
}

#[test]
fn viewport_changed_reaches_rust_with_pages_set() {
    use slint::{Image, Model, ModelRc, VecModel};
    use std::{cell::RefCell, rc::Rc};
    i_slint_backend_testing::init_no_event_loop();
    let w = my_office::MainWindow::new().unwrap();
    let page = |i: i32, y: f32| my_office::PageItem { index: i, x: 16.0, y, w: 600.0, h: 800.0, image: Image::default(), loaded: false };
    w.set_pages(ModelRc::new(VecModel::from(vec![page(0, 16.0), page(1, 832.0)])));
    w.set_content_height(2000.0);
    let got = Rc::new(RefCell::new(None));
    let g = got.clone();
    w.on_viewport_changed(move |y, vw, vh| *g.borrow_mut() = Some((y, vw, vh)));
    w.invoke_viewport_changed(120.0, 800.0, 600.0);
    assert_eq!(*got.borrow(), Some((120.0, 800.0, 600.0)));
    assert_eq!(w.get_pages().row_count(), 2);
}

#[test]
fn choosing_a_theme_reports_it_to_rust() {
    use std::{cell::RefCell, rc::Rc};
    i_slint_backend_testing::init_no_event_loop();
    let w = my_office::MainWindow::new().unwrap();
    assert_eq!(w.get_theme(), "system");
    let got = Rc::new(RefCell::new(String::new()));
    let g = got.clone();
    w.on_theme_changed(move |t| *g.borrow_mut() = t.into());
    w.set_theme("dark".into());
    slint::platform::update_timers_and_animations(); // `changed` handlers run deferred
    assert_eq!(*got.borrow(), "dark");
}

#[test]
fn find_opens_search_bar_and_close_reports_to_rust() {
    use std::{cell::Cell, rc::Rc};
    i_slint_backend_testing::init_no_event_loop();
    let w = my_office::MainWindow::new().unwrap();
    w.set_show_home(false); // the search bar lives in the viewer, hidden while Home shows
    slint::platform::update_timers_and_animations(); // run `changed show-home` (focuses the viewer) now
    assert!(!w.get_search_open());
    w.invoke_open_search();
    assert!(w.get_search_open());
    let closed = Rc::new(Cell::new(false));
    let c = closed.clone();
    w.on_search_closed(move || c.set(true));
    w.set_search_query("halaman".into());
    press_escape(&w);
    assert!(closed.get() && !w.get_search_open());
}

/// Escape in the search field closes the bar.
fn press_escape(w: &my_office::MainWindow) {
    use slint::ComponentHandle;
    use slint::platform::{Key, WindowEvent};
    let k = slint::SharedString::from(Key::Escape);
    w.window().dispatch_event(WindowEvent::KeyPressed { text: k.clone() });
    w.window().dispatch_event(WindowEvent::KeyReleased { text: k });
}

#[test]
fn starts_on_home_and_home_button_returns_there() {
    i_slint_backend_testing::init_no_event_loop();
    let w = my_office::MainWindow::new().unwrap();
    assert!(w.get_show_home());
    w.set_show_home(false);
    w.invoke_go_home();
    assert!(w.get_show_home());
}

#[test]
fn open_recent_reports_key() {
    use slint::{ModelRc, VecModel};
    use std::{cell::RefCell, rc::Rc};
    i_slint_backend_testing::init_no_event_loop();
    let w = my_office::MainWindow::new().unwrap();
    let row = my_office::RecentRow { kind: 1, key: "k1".into(), name: "a.pdf".into(), ..Default::default() };
    w.set_recent(ModelRc::new(VecModel::from(vec![row])));
    let got = Rc::new(RefCell::new(String::new()));
    let g = got.clone();
    w.on_open_recent(move |k| *g.borrow_mut() = k.into());
    w.invoke_open_recent("k1".into());
    assert_eq!(*got.borrow(), "k1");
}

/// Palette → "Search text" with Return: the search box keeps keyboard focus (the palette's deferred
/// close handler used to refocus the page after `open-search`, which on the web also re-entered Slint's input helper).
#[test]
fn palette_search_text_keeps_focus_in_search_box() {
    use slint::platform::WindowEvent;
    use slint::{ComponentHandle, ModelRc, VecModel};
    i_slint_backend_testing::init_no_event_loop();
    let w = my_office::MainWindow::new().unwrap();
    w.set_show_home(false);
    slint::platform::update_timers_and_animations();
    let item = my_office::CommandItem { id: "search.text".into(), title: "Search text".into(), enabled: true, ..Default::default() };
    w.set_palette_items(ModelRc::new(VecModel::from(vec![item])));
    let weak = w.as_weak();
    w.on_run_command(move |id| {
        if id == "search.text" {
            weak.unwrap().invoke_open_search();
        }
    });
    w.invoke_open_palette();
    slint::platform::update_timers_and_animations();
    let key = |t: &str| {
        let t = slint::SharedString::from(t);
        w.window().dispatch_event(WindowEvent::KeyPressed { text: t.clone() });
        w.window().dispatch_event(WindowEvent::KeyReleased { text: t });
    };
    key("\n"); // Return runs the highlighted command
    slint::platform::update_timers_and_animations(); // the palette's `changed` close handler
    assert!(w.get_search_open());
    key("x");
    assert_eq!(w.get_search_query(), "x");
}
