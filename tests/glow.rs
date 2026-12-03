use dynamicbar_native_preview::glow::{Motion, blend, column, vertical};

#[test]
fn glow_has_diffuse_depth_and_transparent_limits() {
    let alpha = |y| blend(column(0.5, 0.0), vertical(y));
    assert!(alpha(10.0) > 0.08);
    assert!(alpha(20.0) > 0.01);
    assert_eq!(
        alpha(0.0),
        0.0,
        "the halo must not begin with a bright rectangular seam"
    );
    assert!(alpha(20.0) > alpha(0.0));
    assert_eq!(alpha(56.0), 0.0);
    assert_eq!(column(0.0, 0.0).0, 0.0);
    assert_eq!(column(1.0, 0.0).0, 0.0);
}

#[test]
fn wave_changes_height_while_remaining_a_broad_cloud() {
    let peak = |phase: f32| -> i32 {
        (0..56)
            .max_by(|a, b| {
                blend(column(1.0 / 6.0, phase), vertical(*a as f32))
                    .total_cmp(&blend(column(1.0 / 6.0, phase), vertical(*b as f32)))
            })
            .unwrap()
    };
    assert!((peak(0.0) - peak(4.0)).abs() >= 8);
    for phase in [0.0, 2.0, 4.0, 6.0] {
        let alpha = |y| blend(column(0.5, phase), vertical(y));
        let maximum = (0..56).map(|y| alpha(y as f32)).fold(0.0, f32::max);
        assert!(
            (0..56)
                .filter(|y| alpha(*y as f32) >= maximum * 0.5)
                .count()
                >= 18
        );
        assert!((0..55).all(|y| (alpha(y as f32 + 1.0) - alpha(y as f32)).abs() < 0.09));
    }
}

#[test]
fn light_moves_in_a_cycle_without_deforming_the_bar() {
    assert!((column(0.3, 0.0).1 - column(0.3, 2.0).1).abs() > 0.1);
    assert!((column(0.3, 0.0).1 - column(0.3, 8.0).1).abs() < 0.001);
    for step in 0..=100 {
        let (edge, wave) = column(step as f32 / 100.0, 1.3);
        assert!((0.0..=1.0).contains(&edge));
        assert!((0.0..=1.0).contains(&wave));
    }
}

#[test]
fn pause_and_reduced_motion_freeze_the_phase() {
    let mut motion = Motion::default();
    assert!(!motion.advance(0.1, false, false));
    assert!(!motion.advance(0.1, true, true));
    assert_eq!(motion.seconds(), 0.0);
    assert!(motion.advance(0.1, true, false));
    let phase = motion.seconds();
    assert!(!motion.advance(f32::NAN, true, false));
    assert_eq!(motion.seconds(), phase);
}
