//! Web entry for the PDF viewer: the desktop app's UI and logic, compiled to wasm32.
//! No files leave the browser. Build with `trunk build` in web/ (wasm32 only).
#![cfg(target_arch = "wasm32")]

use my_office::MainWindow;
use slint::ComponentHandle;
use std::cell::RefCell;
use wasm_bindgen::prelude::*;

thread_local! {
    static UI: RefCell<Option<MainWindow>> = const { RefCell::new(None) };
}

fn ui<R>(f: impl FnOnce(&MainWindow) -> R) -> Option<R> {
    UI.with(|u| u.borrow().as_ref().map(f))
}

fn js_err(e: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&e.to_string())
}

/// Called from index.html. winit's web event loop throws a "control flow" exception on purpose.
#[wasm_bindgen]
pub fn start() -> Result<(), JsValue> {
    let w = MainWindow::new().map_err(js_err)?;
    w.show().map_err(js_err)?;
    UI.with(|u| *u.borrow_mut() = Some(w));
    slint::run_event_loop().map_err(js_err)
}

/// Called from index.html on load and on browser resize: the UI fills the viewport.
#[wasm_bindgen]
pub fn resize(width: f32, height: f32) {
    ui(|w| w.window().set_size(slint::LogicalSize::new(width, height)));
}

/// Called by JS after `initialize_pdfium_render` succeeded: wires the app (its worker binds PDFium).
#[wasm_bindgen]
pub fn pdfium_ready() {
    ui(|w| my_office::app::setup(w, None));
}

// JS calls these from promise continuations, outside any event-loop wakeup: a Slint timer started there (the
// web worker's queue) gets no deadline until the next input event. invoke_from_event_loop wakes the loop first.
#[wasm_bindgen]
pub fn open_pdf(name: String, bytes: Vec<u8>) -> Result<(), JsValue> {
    slint::invoke_from_event_loop(move || my_office::app::open_bytes(name, bytes)).map_err(js_err)
}

/// Called by index.html with the file picked for Insert pages.
#[wasm_bindgen]
pub fn insert_pdf(_name: String, bytes: Vec<u8>) -> Result<(), JsValue> {
    slint::invoke_from_event_loop(move || {
        ui(|w| my_office::app::insert_bytes(w, bytes));
    })
    .map_err(js_err)
}

/// Called by index.html for each file picked for Combine files, in order.
#[wasm_bindgen]
pub fn combine_add_pdf(name: String, bytes: Vec<u8>) -> Result<(), JsValue> {
    slint::invoke_from_event_loop(move || {
        ui(|w| my_office::app::combine_add(w, name, bytes));
    })
    .map_err(js_err)
}

/// Called by index.html when a saved file could not be stored in the recent list (IndexedDB).
#[wasm_bindgen]
pub fn recent_save_failed() -> Result<(), JsValue> {
    slint::invoke_from_event_loop(|| {
        ui(|w| w.invoke_show_toast("Saved, but Recent wasn't updated".into()));
    })
    .map_err(js_err)
}

/// Called by index.html's `myOfficeRecent.publish()` with the recent list as JSON.
#[wasm_bindgen]
pub fn set_recent_web(json: String) -> Result<(), JsValue> {
    slint::invoke_from_event_loop(move || {
        ui(|w| my_office::app::set_recent_web(w, json));
    })
    .map_err(js_err)
}
