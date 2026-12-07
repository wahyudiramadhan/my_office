//! Web: the page's JS helpers (web/index.html). Everything browser-specific the app calls lives here.
#![cfg(target_arch = "wasm32")]

use wasm_bindgen::{prelude::*, JsCast};

#[wasm_bindgen(js_namespace = myOfficeRecent)]
extern "C" {
    /// Stores the file in the recent list; `replace` drops other entries with the same name first.
    #[wasm_bindgen(js_name = put)]
    pub fn recent_put(name: &str, bytes: &[u8], replace: bool);
    #[wasm_bindgen(js_name = open)]
    pub fn recent_open(key: &str);
}

#[wasm_bindgen]
extern "C" {
    /// The browser downloads `bytes` as `name`.
    #[wasm_bindgen(js_name = myOfficeDownload)]
    pub fn download(name: &str, bytes: &[u8]);

    type Global;
    #[wasm_bindgen(method, setter = myOfficeUnsaved)]
    fn set_my_office_unsaved(this: &Global, v: bool);
}

/// Clicks the page's hidden `<input type="file" id=input_id>`; index.html hands the chosen file to Rust.
pub fn pick_file(input_id: &str) -> bool {
    let input = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id(input_id));
    input.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()).map(|e| e.click()).is_some()
}

/// `window.myOfficeUnsaved`: index.html's `beforeunload` asks before leaving while it is true.
pub fn set_unsaved(any: bool) {
    if let Some(w) = web_sys::window() {
        w.unchecked_into::<Global>().set_my_office_unsaved(any);
    }
}
