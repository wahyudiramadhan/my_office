use std::path::PathBuf;

pub fn lib_dir() -> PathBuf {
    std::env::var_os("PDFIUM_DIR").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/pdfium")
            .join(pdf_core::platform_dir())
    })
}

#[allow(dead_code)] // used by later tasks' tests
pub fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}
