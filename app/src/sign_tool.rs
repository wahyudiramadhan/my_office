//! Fill & Sign: the saved signature's shape and where a click or drag puts it on the page.
use crate::settings::StoredSignature;
use pdf_core::{RectPt, SignatureArt};

/// Width (pt) of a signature placed with a click.
pub const CLICK_WIDTH: f32 = 150.0;

/// Strokes drawn in px (y down) → points 0..=1 in their bounding box, with its aspect; `None` if nothing was drawn.
pub fn normalize(strokes_px: &[Vec<(f32, f32)>]) -> Option<StoredSignature> {
    let lines: Vec<&Vec<(f32, f32)>> = strokes_px.iter().filter(|s| s.len() >= 2).collect();
    let pts = || lines.iter().flat_map(|s| s.iter());
    let (x0, x1) = pts().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
    let (y0, y1) = pts().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let m = (x1 - x0).max(y1 - y0);
    if lines.is_empty() || m <= 0.0 {
        return None;
    }
    // a straight line still gets a box at least 1/10 as high (or wide), so it never places as a sliver
    let (w, h) = ((x1 - x0).max(m / 10.0), (y1 - y0).max(m / 10.0));
    let (ox, oy) = ((x0 + x1 - w) / 2.0, (y0 + y1 - h) / 2.0);
    let strokes = lines
        .iter()
        .map(|s| s.iter().map(|p| [(p.0 - ox) / w, (p.1 - oy) / h]).collect())
        .collect();
    Some(StoredSignature::Strokes {
        strokes,
        aspect: w / h,
    })
}

/// Width / height of the signature's box.
pub fn aspect(sig: &StoredSignature) -> f32 {
    match sig {
        StoredSignature::Strokes { aspect, .. } => *aspect,
        // pdf-core sets the text 0.6 × the box height; Times-Italic runs about 0.45 em a character
        StoredSignature::Typed { text } => (0.3 * text.trim().chars().count() as f32).max(1.5),
    }
}

/// The signature's box: a click centres it there, `CLICK_WIDTH` wide; a drag fits it in the dragged box, centred.
pub fn place(sig_aspect: f32, click: (f32, f32), drag: Option<RectPt>) -> RectPt {
    let (cx, cy, w) = match drag {
        Some(d) => (d.x + d.w / 2.0, d.y + d.h / 2.0, d.w.min(d.h * sig_aspect)),
        None => (click.0, click.1, CLICK_WIDTH),
    };
    let h = w / sig_aspect;
    RectPt {
        x: cx - w / 2.0,
        y: cy - h / 2.0,
        w,
        h,
    }
}

pub fn art(sig: &StoredSignature) -> SignatureArt {
    match sig {
        StoredSignature::Strokes { strokes, .. } => SignatureArt::Strokes(
            strokes
                .iter()
                .map(|s| s.iter().map(|&[x, y]| (x, y)).collect())
                .collect(),
        ),
        StoredSignature::Typed { text } => SignatureArt::Typed(text.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn normalize_maps_bbox_to_unit_box() {
        let Some(StoredSignature::Strokes { strokes, aspect }) = normalize(&[
            vec![(10.0, 20.0), (110.0, 70.0)],
            vec![(60.0, 45.0), (60.0, 45.0)],
        ]) else {
            panic!()
        };
        assert!(near(aspect, 2.0));
        assert_eq!(
            strokes,
            vec![vec![[0.0, 0.0], [1.0, 1.0]], vec![[0.5, 0.5], [0.5, 0.5]]]
        );
    }

    #[test]
    fn normalize_empty_is_none() {
        assert_eq!(normalize(&[]), None);
        assert_eq!(normalize(&[vec![], vec![(5.0, 5.0)]]), None); // a lone dot draws nothing
    }

    #[test]
    fn normalize_straight_line_keeps_a_usable_height() {
        let Some(StoredSignature::Strokes { strokes, aspect }) =
            normalize(&[vec![(0.0, 50.0), (200.0, 50.0)]])
        else {
            panic!()
        };
        assert!(aspect.is_finite() && aspect <= 10.0, "{aspect}");
        assert!(near(strokes[0][0][1], 0.5)); // centred in the padded box
    }

    #[test]
    fn click_places_150_pt_wide_centred() {
        let r = place(3.0, (200.0, 300.0), None);
        assert!(near(r.w, 150.0) && near(r.h, 50.0));
        assert!(near(r.x + r.w / 2.0, 200.0) && near(r.y + r.h / 2.0, 300.0));
    }

    #[test]
    fn drag_fits_box_keeping_ratio_centred() {
        // flat box: height limits
        let r = place(
            2.0,
            (0.0, 0.0),
            Some(RectPt {
                x: 10.0,
                y: 10.0,
                w: 300.0,
                h: 50.0,
            }),
        );
        assert!(near(r.h, 50.0) && near(r.w, 100.0) && near(r.x, 110.0) && near(r.y, 10.0));
        // tall box: width limits
        let r = place(
            2.0,
            (0.0, 0.0),
            Some(RectPt {
                x: 10.0,
                y: 10.0,
                w: 100.0,
                h: 300.0,
            }),
        );
        assert!(near(r.w, 100.0) && near(r.h, 50.0) && near(r.x, 10.0) && near(r.y, 135.0));
    }

    #[test]
    fn art_and_aspect_follow_the_signature() {
        let s = StoredSignature::Strokes {
            strokes: vec![vec![[0.0, 1.0], [1.0, 0.0]]],
            aspect: 2.5,
        };
        assert_eq!(
            art(&s),
            SignatureArt::Strokes(vec![vec![(0.0, 1.0), (1.0, 0.0)]])
        );
        assert!(near(aspect(&s), 2.5));
        let t = StoredSignature::Typed {
            text: "Budi Santoso".into(),
        };
        assert_eq!(art(&t), SignatureArt::Typed("Budi Santoso".into()));
        assert!(aspect(&t) > aspect(&StoredSignature::Typed { text: "Bu".into() }));
    }
}
