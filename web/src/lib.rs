//! W0 spike: Slint on wasm32 + PDFium WASM. Opens a PDF chosen in the browser and shows page 1.
//! No files leave the browser. Build with `trunk build` in web/ (wasm32 only).
#![cfg(target_arch = "wasm32")]
slint::include_modules!();

mod web {
    use super::WebWindow;
    use pdf_core::{DocStore, Rotation};
    use slint::{ComponentHandle, Image, Rgba8Pixel, SharedPixelBuffer};
    use std::cell::RefCell;
    use wasm_bindgen::prelude::*;

    thread_local! {
        static UI: RefCell<Option<WebWindow>> = const { RefCell::new(None) };
        static STORE: RefCell<Option<DocStore>> = const { RefCell::new(None) };
    }

    fn ui<R>(f: impl FnOnce(&WebWindow) -> R) -> R {
        UI.with(|u| f(u.borrow().as_ref().expect("start() runs first")))
    }

    #[wasm_bindgen]
    extern "C" {
        /// Defined in index.html: clicks the hidden `<input type=file>`.
        fn pick_pdf_file();
        #[wasm_bindgen(js_namespace = performance)]
        fn now() -> f64;
    }

    /// Called from index.html. winit's web event loop throws a "control flow" exception on purpose.
    #[wasm_bindgen]
    pub fn start() -> Result<(), JsValue> {
        let w = WebWindow::new().map_err(|e| JsValue::from_str(&e.to_string()))?;
        w.on_open_clicked(pick_pdf_file);
        w.show().map_err(|e| JsValue::from_str(&e.to_string()))?;
        UI.with(|u| *u.borrow_mut() = Some(w));
        slint::run_event_loop().map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Called from index.html on load and on browser resize: the UI fills the viewport.
    #[wasm_bindgen]
    pub fn resize(width: f32, height: f32) {
        ui(|w| w.window().set_size(slint::LogicalSize::new(width, height)));
    }

    /// Called by JS after `initialize_pdfium_render` succeeded.
    #[wasm_bindgen]
    pub fn pdfium_ready() -> Result<(), JsValue> {
        pdf_core::init(std::path::Path::new("")).map_err(|e| JsValue::from_str(&e.to_string()))?;
        STORE.with(|s| *s.borrow_mut() = Some(DocStore::new()));
        ui(|w| {
            w.set_ready(true);
            w.set_status("Ready — choose a PDF".into());
        });
        Ok(())
    }

    #[wasm_bindgen]
    pub fn open_pdf(name: String, bytes: Vec<u8>) {
        let t0 = now();
        let res = STORE.with(|s| {
            let mut s = s.borrow_mut();
            let s = s.as_mut().expect("pdfium_ready() runs first");
            let info = s.open_bytes(&name, bytes, None)?;
            let scale = ui(|w| w.window().scale_factor());
            let p = s.render_page(info.id, 0, scale, Rotation::R0)?;
            Ok::<_, pdf_core::CoreError>((info, p))
        });
        ui(|w| match res {
            Ok((info, p)) => {
                w.set_page(Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(&p.rgba, p.width, p.height)));
                w.set_status(format!("{name}: {} pages — page 1 in {:.0} ms", info.page_count, now() - t0).into());
            }
            Err(e) => w.set_status(format!("{name}: {e}").into()),
        });
    }
}
