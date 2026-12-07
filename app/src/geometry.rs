use pdf_core::{PageSize, RectPt, Rotation, TextRun};

/// Map a rect from the R0 displayed page space to the viewer-rotated space (clockwise).
pub fn rotate_rect(r: RectPt, page: PageSize, rot: Rotation) -> RectPt {
    let (pw, ph) = (page.width_pt, page.height_pt);
    match rot {
        Rotation::R0 => r,
        Rotation::R90 => RectPt { x: ph - r.y - r.h, y: r.x, w: r.h, h: r.w },
        Rotation::R180 => RectPt { x: pw - r.x - r.w, y: ph - r.y - r.h, ..r },
        Rotation::R270 => RectPt { x: r.y, y: pw - r.x - r.w, w: r.h, h: r.w },
    }
}

/// Inverse of `rotate_rect` for a point: viewer-rotated pt -> R0 displayed pt.
pub fn unrotate_point(p: (f32, f32), page: PageSize, rot: Rotation) -> (f32, f32) {
    let (pw, ph) = (page.width_pt, page.height_pt);
    match rot {
        Rotation::R0 => p,
        Rotation::R90 => (p.1, ph - p.0),
        Rotation::R180 => (pw - p.0, ph - p.1),
        Rotation::R270 => (pw - p.1, p.0),
    }
}

/// Nearest run to `p` within 4 pt (distance 0 when inside).
pub fn run_at(runs: &[TextRun], p: (f32, f32)) -> Option<usize> {
    let dist = |r: &RectPt| {
        let dx = (r.x - p.0).max(p.0 - (r.x + r.w)).max(0.0);
        let dy = (r.y - p.1).max(p.1 - (r.y + r.h)).max(0.0);
        dx.hypot(dy)
    };
    runs.iter()
        .enumerate()
        .map(|(i, r)| (i, dist(&r.rect)))
        .filter(|&(_, d)| d <= 4.0)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

pub fn selected_text(runs: &[TextRun], a: usize, b: usize) -> String {
    if runs.is_empty() {
        return String::new();
    }
    let (lo, hi) = (a.min(b), a.max(b).min(runs.len() - 1));
    let mut out = String::new();
    for i in lo..=hi {
        if i > lo {
            let (p, c) = (&runs[i - 1].rect, &runs[i].rect);
            if (c.y - p.y).abs() > p.h / 2.0 {
                out.push('\n');
            } else if c.x - (p.x + p.w) > 1.0 {
                out.push(' ');
            }
        }
        out.push_str(&runs[i].text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const A4: PageSize = PageSize { width_pt: 595.0, height_pt: 842.0 };
    fn run(t: &str, x: f32, y: f32, w: f32) -> TextRun {
        TextRun { text: t.into(), rect: RectPt { x, y, w, h: 10.0 } }
    }

    #[test]
    fn rotate_rect_90_on_a4() {
        let r = RectPt { x: 10.0, y: 20.0, w: 30.0, h: 40.0 };
        let o = rotate_rect(r, A4, Rotation::R90);
        assert_eq!(o, RectPt { x: 842.0 - 20.0 - 40.0, y: 10.0, w: 40.0, h: 30.0 });
        assert_eq!(rotate_rect(r, A4, Rotation::R0), r);
        // 4 x 90 returns to origin (page dims swap each step)
        let mut cur = r;
        let mut pg = A4;
        for _ in 0..4 {
            cur = rotate_rect(cur, pg, Rotation::R90);
            pg = PageSize { width_pt: pg.height_pt, height_pt: pg.width_pt };
        }
        assert_eq!(cur, r);
        // R180 and R270 compose consistently with R90
        let r180 = rotate_rect(r, A4, Rotation::R180);
        assert_eq!(r180, RectPt { x: 595.0 - 10.0 - 30.0, y: 842.0 - 20.0 - 40.0, w: 30.0, h: 40.0 });
        let r270 = rotate_rect(rotate_rect(rotate_rect(r, A4, Rotation::R90),
            PageSize { width_pt: 842.0, height_pt: 595.0 }, Rotation::R90), A4, Rotation::R90);
        assert_eq!(rotate_rect(r, A4, Rotation::R270), r270);
    }

    #[test]
    fn unrotate_point_inverts_rotate_rect() {
        for rot in [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270] {
            for p in [(0.0, 0.0), (10.0, 20.0), (595.0, 842.0), (300.5, 7.25)] {
                let r = rotate_rect(RectPt { x: p.0, y: p.1, w: 0.0, h: 0.0 }, A4, rot);
                assert_eq!(unrotate_point((r.x, r.y), A4, rot), p, "{rot:?} {p:?}");
            }
        }
    }

    #[test]
    fn selected_text_spans_runs_in_order_with_spaces_and_newlines() {
        let runs = [
            run("Hello", 0.0, 0.0, 30.0),
            run("world", 40.0, 0.0, 30.0), // gap 10 -> space
            run("!", 70.5, 0.0, 5.0),      // gap 0.5 -> none
            run("Next", 0.0, 20.0, 20.0),  // new line
        ];
        assert_eq!(selected_text(&runs, 0, 3), "Hello world!\nNext");
        assert_eq!(selected_text(&runs, 3, 1), "world!\nNext");
        assert_eq!(selected_text(&runs, 2, 9), "!\nNext");
    }

    #[test]
    fn run_at_returns_none_far_from_text() {
        let runs = [run("a", 0.0, 0.0, 10.0), run("b", 100.0, 0.0, 10.0)];
        assert_eq!(run_at(&runs, (5.0, 5.0)), Some(0));
        assert_eq!(run_at(&runs, (13.0, 5.0)), Some(0));
        assert_eq!(run_at(&runs, (98.0, 5.0)), Some(1));
        assert_eq!(run_at(&runs, (50.0, 5.0)), None);
        assert_eq!(run_at(&runs, (5.0, 30.0)), None);
    }
}
