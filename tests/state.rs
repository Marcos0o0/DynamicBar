use dynamicbar_native_preview::preferences::CompactSize;
use std::time::{Duration, Instant};

use dynamicbar_native_preview::state::{
    Bounds, ManagerRetry, Motion, VolumeGesture, bounded_media_text, placement, playback_bounds,
};

#[test]
fn compact_content_changes_start_from_the_visible_size_and_can_reverse() {
    use dynamicbar_native_preview::state::CompactResize;
    let mut motion = CompactResize::default();
    motion.retarget((280.0, 40.0), true);
    motion.retarget((176.0, 40.0), true);
    assert_eq!(motion.current(), (280.0, 40.0));
    assert!(motion.advance(80.0));
    let visible = motion.current();
    assert!(visible.0 > 176.0 && visible.0 < 280.0);
    motion.retarget((280.0, 40.0), true);
    assert_eq!(motion.current(), visible);
    for _ in 0..80 {
        motion.advance(16.0);
    }
    assert_eq!(motion.current(), (280.0, 40.0));
    assert!(!motion.active());
    motion.retarget((176.0, 40.0), false);
    assert_eq!(motion.current(), (176.0, 40.0));
    assert!(!motion.active());
}

#[test]
fn panel_response_reaches_the_last_tenth_within_one_hundred_eighty_milliseconds() {
    let mut motion = Motion::default();
    motion.update(1.0, 180.0);
    assert!(motion.size(true).1 > 338.0);
}

#[test]
fn compact_sizes_preserve_the_open_panel_and_reverse_without_jumping() {
    let mut motion = Motion::default();
    for (size, music, idle) in [
        (CompactSize::Small, 232.0, 156.0),
        (CompactSize::Medium, 280.0, 176.0),
        (CompactSize::Large, 344.0, 196.0),
    ] {
        motion.snap(0.0);
        assert_eq!(motion.size_for(true, size), (music, 40.0));
        assert_eq!(motion.size_for(false, size), (idle, 40.0));
        motion.update(1.0, 110.0);
        let middle = motion.size_for(true, size);
        assert!(middle.0 > music && middle.0 < 584.0);
        motion.update(0.0, 0.0);
        assert_eq!(motion.size_for(true, size), middle);
        motion.snap(1.0);
        assert_eq!(motion.size_for(true, size), (584.0, 352.0));
        assert_eq!(motion.size_for(false, size), (584.0, 352.0));
    }
}

#[test]
fn window_is_centered_on_a_monitor_with_a_negative_origin() {
    let work = Bounds {
        x: -1600,
        y: 24,
        width: 1600,
        height: 876,
    };
    assert_eq!(
        placement(work, 390, 260, 10),
        Bounds {
            x: -995,
            y: 34,
            width: 390,
            height: 260,
        }
    );
}

#[test]
fn small_work_area_clamps_window_and_keeps_it_inside() {
    let work = Bounds {
        x: 20,
        y: 40,
        width: 180,
        height: 140,
    };
    assert_eq!(placement(work, 390, 260, 12), work);
}

#[test]
fn moving_capsule_reverses_from_its_current_geometry() {
    let mut motion = Motion::default();
    assert!(motion.update(1.0, 90.0));
    let middle = motion.size(false);
    assert!(middle.0 > 176.0 && middle.0 < 584.0);
    assert!(motion.update(0.0, 0.0));
    assert_eq!(motion.size(false), middle);
    assert!(motion.update(0.0, 100.0));
    assert!(motion.size(false).0 < middle.0);
}

#[test]
fn motion_stops_scheduling_when_it_reaches_its_destination() {
    let mut motion = Motion::default();
    assert!(!motion.update(0.0, 16.0));
    assert!(motion.update(1.0, 16.0));
    assert!(!motion.update(1.0, 400.0));
    assert_eq!(motion.size(true), (584.0, 352.0));
    assert!(!motion.update(0.0, 400.0));
    assert_eq!(motion.size(true), (280.0, 40.0));
}

#[test]
fn spring_keeps_its_velocity_when_retargeted() {
    let mut motion = Motion::default();
    motion.update(1.0, 90.0);
    let before = motion.progress;
    motion.update(0.0, 1.0);
    assert!(
        motion.progress > before,
        "Reversal must decelerate from its current velocity"
    );
    motion.update(0.0, 100.0);
    assert!(motion.progress < before);
}

#[test]
fn spring_is_independent_of_frame_partitioning() {
    let mut one = Motion::default();
    let mut many = Motion::default();
    one.update(1.0, 120.0);
    for _ in 0..6 {
        many.update(1.0, 20.0);
    }
    assert!((one.progress - many.progress).abs() < 0.00001);
}

#[test]
fn closing_does_not_hide_most_of_the_panel_in_the_first_100ms() {
    let mut motion = Motion::default();
    motion.snap(1.0);
    assert!(motion.update(0.0, 100.0));
    let height = motion.size(true).1;
    assert!(
        height > 120.0 && height < 240.0,
        "Closure at 100ms: {height}"
    );
}

#[test]
fn reduced_motion_snap_clears_momentum() {
    let mut motion = Motion::default();
    motion.update(1.0, 50.0);
    motion.snap(0.0);
    assert_eq!(motion.size(true), (280.0, 40.0));
    assert!(!motion.update(0.0, 16.0));
}

#[test]
fn invalid_frame_delta_does_not_corrupt_geometry() {
    let mut motion = Motion::default();
    motion.update(1.0, 50.0);
    let size = motion.size(false);
    for delta in [f32::NAN, -5.0, f32::INFINITY] {
        motion.update(1.0, delta);
        assert_eq!(motion.size(false), size);
    }
}

#[test]
fn timeline_ignores_unknown_or_empty_duration() {
    assert_eq!(playback_bounds(0, 0, 10), None);
    assert_eq!(playback_bounds(100, 80, 90), None);
}

#[test]
fn timeline_is_relative_to_its_start_and_clamped_to_range() {
    assert_eq!(playback_bounds(10, 30, 17), Some((7, 20)));
    assert_eq!(playback_bounds(10, 30, -3), Some((0, 20)));
    assert_eq!(playback_bounds(10, 30, 37), Some((20, 20)));
    assert_eq!(
        playback_bounds(i64::MIN, i64::MAX, i64::MAX),
        Some((u64::MAX, u64::MAX))
    );
}

#[test]
fn dragging_volume_cannot_write_to_a_replacement_endpoint() {
    let mut gesture = VolumeGesture::default();
    gesture.begin(7);
    assert_eq!(gesture.for_endpoint(7), Some(7));
    assert_eq!(gesture.for_endpoint(8), None);
    assert_eq!(gesture.for_endpoint(9), None);
    gesture.end();
    assert_eq!(gesture.for_endpoint(9), Some(9));
    gesture.begin(9);
    assert_eq!(gesture.for_endpoint(9), Some(9));
}

#[test]
fn slow_manager_request_has_no_startup_timer_while_in_flight() {
    let start = Instant::now();
    let mut retry = ManagerRetry::new(start);
    assert!(retry.start_if_due(start));
    assert_eq!(retry.deadline(), None);
    assert!(!retry.start_if_due(start + Duration::from_secs(5)));
}

#[test]
fn manager_retry_backs_off_after_failures_and_caps_at_thirty_seconds() {
    let mut now = Instant::now();
    let mut retry = ManagerRetry::new(now);
    for seconds in [1, 2, 4, 8, 16, 30, 30] {
        assert!(retry.start_if_due(now));
        retry.failed(now);
        let next = now + Duration::from_secs(seconds);
        assert_eq!(retry.deadline(), Some(next));
        assert!(!retry.start_if_due(next - Duration::from_millis(1)));
        now = next;
    }
    assert!(retry.start_if_due(now));
    assert_eq!(retry.deadline(), None);
}

#[test]
fn long_media_tag_skips_a_surrogate_pair_that_straddles_the_limit() {
    let prefix = "a".repeat(511);
    let text: Vec<u16> = format!("{prefix}🎵{}", "z".repeat(100_000))
        .encode_utf16()
        .collect();
    let result = bounded_media_text(&text);
    assert_eq!(result.len(), 511);
    assert_eq!(result, prefix);
}

#[test]
fn media_tag_keeps_a_surrogate_pair_wholly_inside_the_limit() {
    let prefix = format!("{}🎵", "a".repeat(510));
    let text: Vec<u16> = format!("{prefix}z").encode_utf16().collect();
    assert_eq!(bounded_media_text(&text), prefix);
}
