pub mod annot_tool;
pub mod app;
pub mod commands;
pub mod form_tool;
pub mod geometry;
pub mod home;
pub mod icons;
pub mod layout;
pub mod open_flow;
pub mod organize;
pub mod page_cache;
#[cfg(target_os = "macos")]
mod quit_mac;
pub mod protect_tool;
pub mod recent;
pub mod save;
#[cfg(target_arch = "wasm32")]
pub mod web;
pub mod search_nav;
pub mod settings;
pub mod shortcuts;
pub mod sign_tool;
pub mod sidebar;
pub mod tabs;
pub mod worker;

slint::include_modules!();

pub fn run() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    app::setup(&ui, std::env::args_os().nth(1).map(Into::into));
    ui.run()
}
