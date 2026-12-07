use dynamicbar_native_preview::visual::{bar_outline, cover_tint};

#[test]
fn adjustable_bottom_corners_preserve_shoulders_and_stay_inside_bounds() {
    use dynamicbar_native_preview::visual::bar_outline_rounded;
    assert_eq!(
        bar_outline(584.0, 352.0),
        bar_outline_rounded(584.0, 352.0, 0)
    );
    for (w, h) in [(584.0, 352.0), (176.0, 40.0), (1.0, 1.0)] {
        let mut variants = Vec::new();
        for rounding in 0..=3 {
            let p = bar_outline_rounded(w, h, rounding);
            assert!(
                p.iter()
                    .all(|&(x, y)| x >= 0.0 && x <= w && y >= 0.0 && y <= h)
            );
            assert_eq!(&p[..18], &bar_outline(w, h)[..18]);
            variants.push(p);
        }
        if w > 100.0 {
            assert!(variants.windows(2).all(|p| p[0] != p[1]));
        }
    }
}

#[test]
fn outline_joins_top_edge_but_keeps_a_straight_lower_edge() {
    let points = bar_outline(390.0, 260.0);
    assert_eq!(points[0], (0.0, 0.0));
    assert_eq!(points[1], (390.0, 0.0));
    assert!(points.contains(&(350.0, 260.0)));
    assert!(points.contains(&(40.0, 260.0)));
    assert!(
        points
            .iter()
            .all(|&(x, y)| (0.0..=390.0).contains(&x) && (0.0..=260.0).contains(&y))
    );
}

#[test]
fn shoulders_and_corners_fit_a_collapsed_bar_and_small_work_area() {
    for (width, height) in [(280.0, 40.0), (126.0, 40.0), (70.0, 28.0), (1.0, 1.0)] {
        let points = bar_outline(width, height);
        assert!(points.iter().all(|&(x, y)| x.is_finite()
            && y.is_finite()
            && x >= 0.0
            && x <= width
            && y >= 0.0
            && y <= height));
        assert!(
            points
                .iter()
                .any(|&(x, y)| x > 0.0 && x < width / 2.0 && y > 0.0)
        );
    }
}

#[test]
fn transparent_art_does_not_tint_the_surface() {
    assert_eq!(cover_tint(&[]), 0x0c0c0e);
    assert_eq!(cover_tint(&[0, 0, 0, 0]), 0x0c0c0e);
}

#[test]
fn tint_uses_premultiplied_bgra_without_darkening_transparent_edges() {
    assert_eq!(
        cover_tint(&[0, 0, 255, 255]),
        cover_tint(&[0, 0, 128, 128, 0, 0, 0, 0])
    );
    let tint = cover_tint(&[0, 0, 255, 255]);
    assert!(((tint >> 16) & 255) > ((tint >> 8) & 255));
    for value in [tint >> 16 & 255, tint >> 8 & 255, tint & 255] {
        assert!(value < 55);
    }
}

#[test]
fn rounded_art_preserves_center_and_premultiplied_transparency() {
    use dynamicbar_native_preview::visual::rounded_art;
    let pixels = [80, 90, 100, 128].repeat(16 * 16);
    let rounded = rounded_art(16, 16, &pixels).unwrap();
    assert_eq!(&rounded[..4], &[0, 0, 0, 0]);
    assert_eq!(
        &rounded[(8 * 16 + 8) * 4..(8 * 16 + 9) * 4],
        &[80, 90, 100, 128]
    );
    assert!(
        rounded
            .chunks_exact(4)
            .all(|p| p[..3].iter().all(|c| *c <= p[3]))
    );
    assert_eq!(pixels[3], 128);
    assert!(rounded_art(16, 16, &[]).is_none());
    assert!(rounded_art(u32::MAX, u32::MAX, &[]).is_none());
}

#[test]
fn rounded_art_masks_the_center_crop_of_wide_images() {
    use dynamicbar_native_preview::visual::rounded_art;
    let pixels = [80, 90, 100, 255].repeat(32 * 16);
    let rounded = rounded_art(32, 16, &pixels).unwrap();
    assert_eq!(&rounded[8 * 4..9 * 4], &[0, 0, 0, 0]);
    assert_eq!(&rounded[..4], &[80, 90, 100, 255]);
}

#[test]
fn artwork_accent_ignores_transparent_pixels_and_favors_color() {
    use dynamicbar_native_preview::visual::cover_accent;
    assert_eq!(
        cover_accent(&[20, 20, 20, 255, 80, 170, 240, 255, 255, 255, 255, 0]),
        0xf0aa50
    );
    assert_eq!(
        cover_accent(&[0, 0, 128, 128]),
        cover_accent(&[0, 0, 255, 255])
    );
}

#[test]
fn empty_or_transparent_artwork_keeps_a_neutral_accent() {
    use dynamicbar_native_preview::visual::{BASE, cover_accent};
    assert_eq!(cover_accent(&[]), BASE);
    assert_eq!(cover_accent(&[255, 255, 255, 0]), BASE);
}

#[test]
fn artwork_sampling_does_not_alias_to_only_the_first_image_column() {
    use dynamicbar_native_preview::visual::cover_accent;
    let mut pixels = [20, 20, 20, 255].repeat(128 * 128);
    for y in 30..60 {
        for x in 60..100 {
            pixels[(y * 128 + x) * 4..(y * 128 + x + 1) * 4].copy_from_slice(&[80, 170, 240, 255]);
        }
    }
    assert_eq!(cover_accent(&pixels), 0xf0aa50);
}

#[test]
fn notification_icons_trim_transparent_space_without_stretching_the_logo() {
    use dynamicbar_native_preview::visual::notification_icon;
    let mut source = vec![0u8; 48 * 48 * 4];
    for y in 20..28 {
        for x in 21..27 {
            source[(y * 48 + x) * 4..(y * 48 + x) * 4 + 4].copy_from_slice(&[30, 60, 90, 255]);
        }
    }
    let (side, pixels) = notification_icon(48, 48, &source).unwrap();
    assert_eq!(side, 10);
    assert_eq!(
        pixels
            .iter()
            .skip(3)
            .step_by(4)
            .filter(|a| **a == 255)
            .count(),
        48
    );
    assert_eq!(
        &pixels[((side + 2) * 4) as usize..((side + 2) * 4 + 4) as usize],
        &[30, 60, 90, 255]
    );
    assert!(pixels[..side as usize * 4].iter().all(|v| *v == 0));
    assert!(notification_icon(48, 48, &vec![0; 48 * 48 * 4]).is_none());
    assert!(notification_icon(48, 48, &source[..20]).is_none());
    assert!(notification_icon(0, 48, &[]).is_none());
    let opaque = vec![255; 16 * 8 * 4];
    let (side, pixels) = notification_icon(16, 8, &opaque).unwrap();
    assert_eq!(side, 20);
    assert_eq!(
        pixels
            .iter()
            .skip(3)
            .step_by(4)
            .filter(|a| **a == 255)
            .count(),
        128
    );
}
