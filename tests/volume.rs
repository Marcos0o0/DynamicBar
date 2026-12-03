use dynamicbar_native_preview::volume::{VolumeChange, Wheel};

#[test]
fn wheel_accumulates_small_deltas_and_resets_on_reversal_or_device_change() {
    let mut wheel = Wheel::default();
    assert_eq!(wheel.feed(1, 40), 0);
    assert_eq!(wheel.feed(1, 40), 0);
    assert_eq!(wheel.feed(1, 40), 2);
    assert_eq!(wheel.feed(1, 80), 0);
    assert_eq!(wheel.feed(1, -80), 0);
    assert_eq!(wheel.feed(1, -40), -2);
    assert_eq!(wheel.feed(1, 80), 0);
    assert_eq!(wheel.feed(2, 40), 0);
    assert_eq!(wheel.feed(2, 80), 2);
    assert_eq!(wheel.feed(2, i16::MAX), 6);
    wheel.reset();
    assert_eq!(wheel.feed(2, -40), 0);
}

#[test]
fn coalesced_volume_changes_match_each_step_even_after_hitting_limits() {
    for start in 0..=100u8 {
        for deltas in [
            [6, -2, 4, -6],
            [100, -2, -100, 2],
            [i16::MAX, i16::MIN, 2, 6],
        ] {
            let mut change = VolumeChange::default();
            let mut expected = start;
            for delta in deltas {
                change.nudge(delta);
                expected = (i32::from(expected) + i32::from(delta)).clamp(0, 100) as u8;
            }
            assert_eq!(change.apply(start), expected);
        }
    }
}

#[test]
fn absolute_volume_replaces_pending_adjustments_and_then_accepts_nudges() {
    let mut change = VolumeChange::absolute(98);
    change.nudge(6);
    change.nudge(-2);
    assert_eq!(change.apply(12), 98);
    assert_eq!(VolumeChange::absolute(255).apply(12), 100);
}
