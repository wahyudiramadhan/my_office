fn main() {
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        slint_build::compile("ui/web.slint").unwrap();
    }
}
