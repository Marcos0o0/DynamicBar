use dynamicbar_native_preview::snooze::Snooze;
#[test]
fn explicit_hide_expires_once_and_manual_open_cancels_it() {
    let mut s = Snooze::default();
    assert_eq!(s.remaining(100), None);
    s.begin(900, 100).unwrap();
    assert_eq!(s.remaining(101), Some(899));
    assert!(!s.expire(999));
    assert!(s.expire(1000));
    assert!(!s.expire(1001));
    s.begin(1800, 2000).unwrap();
    s.cancel();
    assert_eq!(s.remaining(2001), None);
}
#[test]
fn invalid_requests_keep_the_previous_hide_and_sleep_does_not_restart_it() {
    let mut s = Snooze::default();
    s.begin(3600, 100).unwrap();
    assert!(s.begin(0, 100).is_err());
    assert!(s.begin(900, u64::MAX).is_err());
    assert_eq!(s.remaining(101), Some(3599));
    assert!(s.expire(10000));
    assert_eq!(s.remaining(10000), None);
}
