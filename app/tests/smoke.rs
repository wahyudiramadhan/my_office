#[test]
fn main_window_constructs_headless() {
    i_slint_backend_testing::init_no_event_loop();
    let w = my_office::MainWindow::new().unwrap();
    assert_eq!(w.get_app_title(), "My Office — PDF");
}
