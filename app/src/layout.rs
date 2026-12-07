use pdf_core::{PageSize, Rotation};

pub const PX_PER_PT: f32 = 96.0 / 72.0;
pub const PAGE_GAP: f32 = 16.0;
pub const MIN_ZOOM: f32 = 0.25;
pub const MAX_ZOOM: f32 = 4.0;
pub const ZOOM_STEPS: [f32; 9] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 3.0, 4.0];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ViewMode {
    Single,
    Continuous,
    TwoPage,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    None,
    Width,
    Page,
}

/// Position and size in logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub index: u16,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub struct Layout {
    pub placed: Vec<Placed>,
    pub content_w: f32,
    pub content_h: f32,
}

/// Page size in px at `zoom`, after viewer rotation.
fn px_size(p: &PageSize, zoom: f32, rot: Rotation) -> (f32, f32) {
    let (w, h) = match rot {
        Rotation::R90 | Rotation::R270 => (p.height_pt, p.width_pt),
        _ => (p.width_pt, p.height_pt),
    };
    (w * PX_PER_PT * zoom, h * PX_PER_PT * zoom)
}

pub fn compute_layout(
    pages: &[PageSize],
    mode: ViewMode,
    zoom: f32,
    rot: Rotation,
    current: u16,
) -> Layout {
    // Rows of (page index, w, h): one page per row, or pairs in TwoPage.
    let sz = |i: usize| px_size(&pages[i], zoom, rot);
    let rows: Vec<Vec<usize>> = match mode {
        ViewMode::Single => (pages.len() > current as usize)
            .then(|| vec![vec![current as usize]])
            .unwrap_or_default(),
        ViewMode::Continuous => (0..pages.len()).map(|i| vec![i]).collect(),
        ViewMode::TwoPage => (0..pages.len()).step_by(2).map(|i| (i..pages.len().min(i + 2)).collect()).collect(),
    };
    let row_w = |r: &Vec<usize>| r.iter().map(|&i| sz(i).0).sum::<f32>() + PAGE_GAP * (r.len() - 1) as f32;
    let content_w = rows.iter().map(row_w).fold(0.0, f32::max) + 2.0 * PAGE_GAP;
    let mut placed = Vec::new();
    let mut y = PAGE_GAP;
    for r in &rows {
        let mut x = (content_w - row_w(r)) / 2.0;
        let mut row_h: f32 = 0.0;
        for &i in r {
            let (w, h) = sz(i);
            placed.push(Placed { index: i as u16, x, y, w, h });
            x += w + PAGE_GAP;
            row_h = row_h.max(h);
        }
        y += row_h + PAGE_GAP;
    }
    Layout { placed, content_w, content_h: y }
}

pub fn visible_pages(l: &Layout, scroll_y: f32, viewport_h: f32, overscan: usize) -> Vec<u16> {
    let vis = |p: &Placed| p.y < scroll_y + viewport_h && p.y + p.h > scroll_y;
    let (Some(first), Some(last)) = (l.placed.iter().position(vis), l.placed.iter().rposition(vis)) else {
        return Vec::new();
    };
    let lo = first.saturating_sub(overscan);
    let hi = (last + overscan).min(l.placed.len() - 1);
    l.placed[lo..=hi].iter().map(|p| p.index).collect()
}

pub fn dominant_page(l: &Layout, scroll_y: f32, viewport_h: f32) -> u16 {
    let area = |p: &Placed| ((p.y + p.h).min(scroll_y + viewport_h) - p.y.max(scroll_y)).max(0.0) * p.w;
    let mut best: Option<(&Placed, f32)> = None;
    for p in &l.placed {
        let a = area(p);
        if best.map_or(true, |(_, b)| a > b) {
            best = Some((p, a));
        }
    }
    best.map_or(0, |(p, _)| p.index)
}

/// The current page after a refresh. `jump_target` is the scroll_y of the last programmatic jump:
/// while the scroll still sits there and `prev` is visible, keep `prev` (pages sharing a row, or a
/// clamped scroll, would otherwise snap back); once the user scrolls away, follow `dominant_page`.
pub fn page_after_scroll(prev: u16, jump_target: Option<f32>, scroll_y: f32, l: &Layout, viewport_h: f32) -> u16 {
    let at_jump = jump_target.is_some_and(|t| (t - scroll_y).abs() < 0.5);
    let prev_visible = l.placed.iter().any(|p| p.index == prev && p.y < scroll_y + viewport_h && p.y + p.h > scroll_y);
    if at_jump && prev_visible {
        prev
    } else {
        dominant_page(l, scroll_y, viewport_h)
    }
}

/// Scroll offset that puts the top of `page` at the top of the viewport, clamped to the content.
pub fn scroll_for_page(l: &Layout, page: u16, viewport_h: f32) -> f32 {
    let y = l.placed.iter().find(|q| q.index == page).map_or(0.0, |q| q.y - PAGE_GAP);
    y.clamp(0.0, (l.content_h - viewport_h).max(0.0))
}

/// Unclamped target of PageDown (`dir` 1) / PageUp (-1): a whole row in TwoPage mode.
pub fn step_page(page: u16, mode: ViewMode, dir: i8) -> i64 {
    let (row_start, step) = if mode == ViewMode::TwoPage { (page - page % 2, 2) } else { (page, 1) };
    row_start as i64 + dir as i64 * step
}

pub fn fit_zoom(
    pages: &[PageSize],
    mode: ViewMode,
    rot: Rotation,
    fit: Fit,
    viewport_w: f32,
    viewport_h: f32,
) -> f32 {
    if fit == Fit::None || pages.is_empty() {
        return 1.0f32.clamp(MIN_ZOOM, MAX_ZOOM);
    }
    // Layout at zoom 1 gives widest row and tallest page directly.
    let l = compute_layout(pages, if mode == ViewMode::Single { ViewMode::Continuous } else { mode }, 1.0, rot, 0);
    let wz = (viewport_w - 2.0 * PAGE_GAP) / (l.content_w - 2.0 * PAGE_GAP);
    let z = if fit == Fit::Width {
        wz
    } else {
        let tallest = l.placed.iter().map(|p| p.h).fold(0.0, f32::max);
        wz.min((viewport_h - 2.0 * PAGE_GAP) / tallest)
    };
    z.clamp(MIN_ZOOM, MAX_ZOOM)
}

pub fn render_scale(zoom: f32, scale_factor: f32) -> f32 {
    ((zoom * PX_PER_PT * scale_factor * 4.0 - 1e-3).ceil() / 4.0).max(0.25)
}

pub fn next_zoom(zoom: f32, dir: i8) -> f32 {
    const EPS: f32 = 1e-4;
    let z = if dir > 0 {
        ZOOM_STEPS.iter().copied().find(|&s| s > zoom + EPS).unwrap_or(MAX_ZOOM)
    } else {
        ZOOM_STEPS.iter().rev().copied().find(|&s| s < zoom - EPS).unwrap_or(MIN_ZOOM)
    };
    z.clamp(MIN_ZOOM, MAX_ZOOM)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: PageSize = PageSize { width_pt: 595.0, height_pt: 842.0 };
    const LAND: PageSize = PageSize { width_pt: 842.0, height_pt: 595.0 };
    const E: f32 = 1e-3;
    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < E
    }
    fn h() -> f32 {
        842.0 * PX_PER_PT
    }

    #[test]
    fn continuous_stacks_pages_with_gap() {
        let l = compute_layout(&[A4; 3], ViewMode::Continuous, 1.0, Rotation::R0, 0);
        assert!(near(l.placed[0].y, 16.0) && near(l.placed[0].h, h()));
        assert!(near(l.placed[1].y, 16.0 + h() + 16.0));
        assert!(near(l.content_h, 16.0 + 3.0 * (h() + 16.0)));
    }

    #[test]
    fn scroll_for_page_follows_the_layout_it_is_given() {
        // the same page sits at different offsets after a re-fit, so a jump has to be recomputed
        let wide = compute_layout(&[A4; 40], ViewMode::Continuous, 1.2, Rotation::R0, 0);
        let narrow = compute_layout(&[A4; 40], ViewMode::Continuous, 0.84, Rotation::R0, 0);
        let (a, b) = (scroll_for_page(&wide, 21, 700.0), scroll_for_page(&narrow, 21, 700.0));
        assert!(a > b && b > 0.0);
        assert!(near(scroll_for_page(&narrow, 999, 700.0), 0.0)); // unknown page
        assert!(near(scroll_for_page(&narrow, 39, 1500.0), narrow.content_h - 1500.0)); // clamped to the end
    }

    #[test]
    fn rotation_90_swaps_w_and_h() {
        let l = compute_layout(&[A4], ViewMode::Continuous, 1.0, Rotation::R90, 0);
        assert!(near(l.placed[0].w, h()) && near(l.placed[0].h, 595.0 * PX_PER_PT));
    }

    #[test]
    fn two_page_places_pairs_side_by_side_centred() {
        let l = compute_layout(&[A4; 3], ViewMode::TwoPage, 1.0, Rotation::R0, 0);
        let w = 595.0 * PX_PER_PT;
        assert!(near(l.content_w, 2.0 * w + 16.0 + 32.0));
        assert!(near(l.placed[0].y, l.placed[1].y));
        assert!(near(l.placed[1].x, l.placed[0].x + w + 16.0));
        assert!(near(l.placed[0].x, 16.0));
        assert!(near(l.placed[2].y, 16.0 + h() + 16.0));
        // lone page in row 2 is centred
        assert!(near(l.placed[2].x, (l.content_w - w) / 2.0));
    }

    #[test]
    fn single_places_only_current_page() {
        let l = compute_layout(&[A4; 3], ViewMode::Single, 1.0, Rotation::R0, 2);
        assert_eq!(l.placed.len(), 1);
        assert_eq!(l.placed[0].index, 2);
        assert!(near(l.placed[0].y, 16.0));
    }

    #[test]
    fn mixed_widths_centre_on_widest_page() {
        let l = compute_layout(&[A4, LAND], ViewMode::Continuous, 1.0, Rotation::R0, 0);
        assert!(near(l.content_w, 842.0 * PX_PER_PT + 32.0));
        let p = l.placed[0];
        assert!(near(p.x, (l.content_w - p.w) / 2.0));
        assert!(near(l.placed[1].x, 16.0));
    }

    #[test]
    fn visible_pages_includes_overscan_and_clamps() {
        let l = compute_layout(&[A4; 10], ViewMode::Continuous, 1.0, Rotation::R0, 0);
        assert_eq!(visible_pages(&l, 0.0, 100.0, 0), vec![0]);
        assert_eq!(visible_pages(&l, 0.0, 100.0, 2), vec![0, 1, 2]);
        let y5 = l.placed[5].y;
        assert_eq!(visible_pages(&l, y5, 100.0, 1), vec![4, 5, 6]);
        assert_eq!(visible_pages(&l, 1e9, 100.0, 1), Vec::<u16>::new());
    }

    #[test]
    fn dominant_page_is_largest_visible_area() {
        let l = compute_layout(&[A4; 3], ViewMode::Continuous, 1.0, Rotation::R0, 0);
        let y1 = l.placed[1].y;
        assert_eq!(dominant_page(&l, 0.0, 300.0), 0);
        assert_eq!(dominant_page(&l, y1 - 50.0, 300.0), 1);
        assert_eq!(dominant_page(&l, y1 - 250.0, 300.0), 0);
    }

    #[test]
    fn two_page_jump_to_right_page_is_kept_and_page_down_steps_a_row() {
        let l = compute_layout(&[A4; 5], ViewMode::TwoPage, 1.0, Rotation::R0, 0);
        assert_eq!(page_after_scroll(1, Some(0.0), 0.0, &l, 600.0), 1);
        assert_eq!(step_page(0, ViewMode::TwoPage, 1), 2);
        assert_eq!(step_page(1, ViewMode::TwoPage, 1), 2);
        assert_eq!(step_page(3, ViewMode::TwoPage, -1), 0);
        assert_eq!(step_page(3, ViewMode::Continuous, 1), 4);
    }

    #[test]
    fn clamped_scroll_keeps_jumped_to_page() {
        // all three pages fit at 25%: scroll is clamped to 0, yet the jump to page 2 must stick
        let l = compute_layout(&[A4; 3], ViewMode::Continuous, 0.25, Rotation::R0, 0);
        assert_eq!(page_after_scroll(2, Some(0.0), 0.0, &l, 2000.0), 2);
    }

    #[test]
    fn user_scroll_adopts_dominant_page() {
        let l = compute_layout(&[A4; 3], ViewMode::Continuous, 1.0, Rotation::R0, 0);
        let y1 = l.placed[1].y;
        assert_eq!(page_after_scroll(0, Some(0.0), y1, &l, 300.0), 1);
        assert_eq!(page_after_scroll(2, None, 0.0, &l, 300.0), 0);
    }

    #[test]
    fn fit_width_is_viewport_minus_gaps_over_widest_px() {
        let z = fit_zoom(&[A4, LAND], ViewMode::Continuous, Rotation::R0, Fit::Width, 1000.0, 800.0);
        assert!(near(z, (1000.0 - 32.0) / (842.0 * PX_PER_PT)));
        let zp = fit_zoom(&[A4], ViewMode::Continuous, Rotation::R0, Fit::Page, 5000.0, 600.0);
        assert!(near(zp, (600.0 - 32.0) / h()));
        assert!(near(fit_zoom(&[A4], ViewMode::Continuous, Rotation::R0, Fit::Width, 10.0, 10.0), MIN_ZOOM));
    }

    #[test]
    fn render_scale_rounds_up_to_quarter() {
        assert!(near(render_scale(1.0, 2.0), 2.75));
        assert!(near(render_scale(0.75, 1.0), 1.0));
    }

    #[test]
    fn next_zoom_steps_and_clamps() {
        assert!(near(next_zoom(1.0, 1), 1.25));
        assert!(near(next_zoom(4.0, 1), 4.0));
        assert!(near(next_zoom(1.1, -1), 1.0));
        assert!(near(next_zoom(0.25, -1), 0.25));
    }
}
