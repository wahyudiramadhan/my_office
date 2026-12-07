pub mod geometry;
pub mod layout;
pub mod open_flow;
pub mod page_cache;
pub mod recent;
pub mod search_nav;
pub mod shortcuts;
pub mod tabs;
pub mod worker;

slint::include_modules!();

pub fn run() -> Result<(), slint::PlatformError> {
    MainWindow::new()?.run()
}
