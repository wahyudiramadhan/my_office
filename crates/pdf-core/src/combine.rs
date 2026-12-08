use crate::{edit::History, engine::pdfium, store::lock, CoreError, DocInfo, DocStore};
use pdfium_render::prelude::*;
use std::path::PathBuf;

impl DocStore {
    /// Merges `files` (name, bytes), in order, into a new unsaved document named `name`; the sources stay untouched.
    pub fn combine(&mut self, name: &str, files: Vec<(String, Vec<u8>)>) -> Result<DocInfo, CoreError> {
        if files.len() < 2 {
            return Err(CoreError::InvalidEdit("pick at least two files".into()));
        }
        let _g = lock(); // held through `load`, which requires it
        let bytes = {
            let mut out = pdfium().create_new_pdf().map_err(|e| CoreError::Corrupt(e.to_string()))?;
            for (file, data) in files {
                let src = pdfium().load_pdf_from_byte_vec(data, None).map_err(|e| {
                    CoreError::InvalidEdit(match e {
                        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                            format!("\"{file}\" is password-protected")
                        }
                        _ => format!("\"{file}\" can't be read"),
                    })
                })?;
                let n = src.pages().len();
                if n == 0 {
                    return Err(CoreError::InvalidEdit(format!("\"{file}\" has no pages")));
                }
                let at = out.pages().len();
                if u32::from(at) + u32::from(n) > u32::from(u16::MAX) {
                    return Err(CoreError::InvalidEdit("too many pages".into()));
                }
                out.pages_mut().copy_page_range_from_document(&src, 0..=n - 1, at).map_err(|e| CoreError::Corrupt(e.to_string()))?;
            }
            out.save_to_bytes().map_err(|e| CoreError::Corrupt(e.to_string()))?
        };
        let key = PathBuf::from(format!("{name}#combined#{}", self.next_id));
        let info = self.load(key, PathBuf::from(name), bytes, None)?;
        if let Some(e) = self.docs.get_mut(&info.id) {
            e.history = History::unsaved();
        }
        Ok(info)
    }
}
