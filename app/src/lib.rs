pub mod geometry;
pub mod layout;

slint::include_modules!();

pub fn run() -> Result<(), slint::PlatformError> {
    MainWindow::new()?.run()
}
