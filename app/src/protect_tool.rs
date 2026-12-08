//! Protect a PDF: a password-locked copy of the active tab, saved as a new file (desktop) or downloaded (web).
use crate::{app::AppState, save::protected_name, worker::Request, MainWindow};
use slint::ComponentHandle;
use std::{cell::RefCell, path::PathBuf, rc::Rc};

pub fn open(ui: &MainWindow, st: &Rc<RefCell<AppState>>) {
    if ui.get_show_home() || st.borrow().tabs.active_tab().is_none() {
        return ui.invoke_show_toast("Open a PDF first".into());
    }
    ui.invoke_open_protect();
}

pub fn wire(ui: &MainWindow, st: &Rc<RefCell<AppState>>) {
    let (w, st) = (ui.as_weak(), Rc::downgrade(st));
    ui.on_protect_run(move |password, allow_print, allow_copy| {
        let (Some(ui), Some(st)) = (w.upgrade(), st.upgrade()) else { return };
        ui.invoke_close_protect();
        let Some((id, path)) = st.borrow().tabs.active_tab().map(|t| (t.doc.id, t.doc.path.clone())) else { return };
        let password = password.to_string();
        #[cfg(target_arch = "wasm32")]
        crate::app::send(&st, Request::Protect { id, password, allow_print, allow_copy, out: PathBuf::from(protected_name(&path)) });
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut dialog = rfd::AsyncFileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(protected_name(&path));
            if let Some(d) = path.parent().filter(|d| d.is_absolute()) {
                dialog = dialog.set_directory(d);
            }
            let st = Rc::downgrade(&st);
            let spawned = slint::spawn_local(async move {
                let Some(f) = dialog.save_file().await else { return };
                let out: PathBuf = f.path().to_path_buf();
                if let Some(st) = st.upgrade() {
                    crate::app::send(&st, Request::Protect { id, password, allow_print, allow_copy, out });
                }
            });
            if let Err(e) = spawned {
                ui.invoke_show_toast(format!("Couldn't protect: {e}").into());
            }
        }
    });
}

pub fn done(ui: &MainWindow, res: Result<String, String>) {
    let msg = match res {
        Ok(name) => format!("Saved a password-protected copy: {name}"),
        Err(e) => format!("Couldn't protect: {e}"),
    };
    ui.invoke_show_toast(msg.into());
}
