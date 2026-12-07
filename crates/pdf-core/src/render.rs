use crate::{store::lock, CoreError, DocId, DocStore};
use pdfium_render::prelude::*;

pub const MAX_RENDER_SIDE_PX: u32 = 8192;
pub const MIN_SCALE: f32 = 0.05;
pub const MAX_SCALE: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rotation {
    R0,
    R90,
    R180,
    R270,
}

impl Rotation {
    pub fn next(self) -> Rotation {
        match self {
            Rotation::R0 => Rotation::R90,
            Rotation::R90 => Rotation::R180,
            Rotation::R180 => Rotation::R270,
            Rotation::R270 => Rotation::R0,
        }
    }

    pub fn degrees(self) -> u16 {
        match self {
            Rotation::R0 => 0,
            Rotation::R90 => 90,
            Rotation::R180 => 180,
            Rotation::R270 => 270,
        }
    }
}

/// Opaque RGBA, 4 bytes per pixel, white background.
pub struct RenderedPage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl DocStore {
    /// `scale` = device pixels per PDF point.
    pub fn render_page(&self, id: DocId, page: u16, scale: f32, rotation: Rotation) -> Result<RenderedPage, CoreError> {
        let entry = self.docs.get(&id).ok_or(CoreError::UnknownDoc(id.0))?;
        let count = entry.info.page_count;
        let size = entry.info.pages.get(page as usize).ok_or(CoreError::PageOutOfRange { page, count })?;
        let (mut w_pt, mut h_pt) = (size.width_pt, size.height_pt);
        if matches!(rotation, Rotation::R90 | Rotation::R270) {
            std::mem::swap(&mut w_pt, &mut h_pt);
        }
        let mut scale = if scale.is_nan() { MIN_SCALE } else { scale.clamp(MIN_SCALE, MAX_SCALE) };
        let longest = w_pt.max(h_pt) * scale;
        if longest > MAX_RENDER_SIDE_PX as f32 {
            scale *= MAX_RENDER_SIDE_PX as f32 / longest;
        }
        let w = ((w_pt * scale).round() as i32).clamp(1, MAX_RENDER_SIDE_PX as i32);
        let h = ((h_pt * scale).round() as i32).clamp(1, MAX_RENDER_SIDE_PX as i32);

        let _g = lock();
        let p = entry.doc.pages().get(page).map_err(|e| CoreError::Corrupt(e.to_string()))?;
        let rot = match rotation {
            Rotation::R0 => PdfPageRenderRotation::None,
            Rotation::R90 => PdfPageRenderRotation::Degrees90,
            Rotation::R180 => PdfPageRenderRotation::Degrees180,
            Rotation::R270 => PdfPageRenderRotation::Degrees270,
        };
        let cfg = PdfRenderConfig::new()
            .set_target_size(w, h)
            .set_clear_color(PdfColor::WHITE)
            .rotate(rot, false)
            .render_form_data(true);
        let bmp = p.render_with_config(&cfg).map_err(|e| CoreError::Corrupt(e.to_string()))?;
        Ok(RenderedPage { width: bmp.width() as u32, height: bmp.height() as u32, rgba: bmp.as_rgba_bytes() })
    }
}
