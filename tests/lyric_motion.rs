use dynamicbar_native_preview::lyric_motion::{Key, Motion};
use std::time::{Duration, Instant};

fn key(track: u64, line: usize) -> Key {
    Key {
        track,
        line: Some(line),
        current: true,
    }
}

#[test]
fn a_line_change_animates_once_and_idle_refreshes_do_not_restart_it() {
    let now = Instant::now();
    let mut motion = Motion::default();
    motion.retarget(key(1, 0), true, now);
    assert!(!motion.active(now));
    motion.retarget(key(1, 1), true, now);
    assert_eq!(motion.progress(now), 0.0);
    let halfway = now + Duration::from_millis(110);
    assert!(motion.active(halfway));
    assert!((motion.progress(halfway) - 0.5).abs() < 0.001);
    motion.retarget(key(1, 1), true, halfway);
    assert!(motion.active(now + Duration::from_millis(200)));
    assert_eq!(motion.progress(now + Duration::from_millis(220)), 1.0);
    assert!(!motion.active(now + Duration::from_millis(220)));
}

#[test]
fn new_songs_seeks_gaps_and_reduced_motion_never_scroll_old_lyrics() {
    let now = Instant::now();
    for next in [
        key(2, 1),
        key(1, 8),
        key(1, 0),
        Key {
            track: 1,
            line: Some(1),
            current: false,
        },
    ] {
        let mut motion = Motion::default();
        motion.retarget(key(1, 0), true, now);
        motion.retarget(next, true, now);
        assert!(!motion.active(now));
    }
    let mut motion = Motion::default();
    motion.retarget(key(1, 0), true, now);
    motion.retarget(key(1, 1), true, now);
    assert!(motion.active(now));
    motion.retarget(key(1, 1), false, now);
    assert!(!motion.active(now));
    assert_eq!(motion.progress(now), 1.0);
}
#[test]
fn compact_line_scroll_waits_then_stops_at_the_end() {
    use dynamicbar_native_preview::lyric_motion::compact_offset;
    assert_eq!(compact_offset(1.5, 80.0), 0.0);
    assert!((compact_offset(2.5, 80.0) - 24.0).abs() < 0.01);
    assert_eq!(compact_offset(100.0, 80.0), 80.0);
    assert_eq!(compact_offset(5.0, -1.0), 0.0);
}
