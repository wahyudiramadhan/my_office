use crate::CoreError;
use pdfium_render::prelude::Pdfium;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

static PDFIUM: OnceLock<Pdfium> = OnceLock::new();
// Serializes init: a second Pdfium dropped on a lost race would call FPDF_DestroyLibrary.
static INIT: Mutex<()> = Mutex::new(());

/// Binds PDFium from `lib_dir`. Idempotent; a failed call leaves no state behind.
pub fn init(lib_dir: &Path) -> Result<(), CoreError> {
    let _guard = INIT.lock().unwrap_or_else(|e| e.into_inner());
    if PDFIUM.get().is_some() {
        return Ok(());
    }
    let missing = |e: &dyn std::fmt::Display| CoreError::LibraryMissing(format!("{}: {e}", lib_dir.display()));
    // On wasm32 the PDFium module is loaded by JS (`initialize_pdfium_render`); lib_dir is unused.
    #[cfg(target_arch = "wasm32")]
    let bindings = Pdfium::bind_to_system_library().map_err(|e| missing(&e))?;
    #[cfg(not(target_arch = "wasm32"))]
    let bindings = Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(lib_dir))
        .map_err(|e| missing(&e))?;
    let _ = PDFIUM.set(Pdfium::new(bindings)); // cannot fail: set only under INIT lock
    Ok(())
}

pub(crate) fn pdfium() -> &'static Pdfium {
    PDFIUM.get().expect("pdf_core::init must be called first")
}

pub fn platform_dir() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "mac-arm64",
        ("macos", _) => "mac-x64",
        _ => "win-x64",
    }
}
