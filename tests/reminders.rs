use dynamicbar_native_preview::reminders::Notices;
use std::time::{Duration, Instant};

#[test]
fn clearing_or_rescheduling_pending_items_retires_the_active_preview() {
    let instant = Instant::now();
    for (next, now) in [
        (vec![], 20),
        (vec![(1, 30, "Uno".into())], 20),
        (vec![(1, 20, "Uno".into())], 19),
    ] {
        let mut notices = Notices::default();
        notices.update(&[], 10, instant, false, false);
        assert_eq!(
            notices
                .update(&[(1, 20, "Uno".into())], 20, instant, false, false)
                .as_deref(),
            Some("Uno")
        );
        assert!(
            notices
                .update(&next, now, instant + Duration::from_secs(1), false, false)
                .is_none()
        );
        assert!(
            notices
                .remaining(instant + Duration::from_secs(1))
                .is_none()
        );
    }
}

#[test]
fn changing_pending_members_retires_old_summary_and_return_uses_the_current_count() {
    let instant = Instant::now();
    let mut notices = Notices::default();
    let items = [(1, 10, "Uno".into()), (2, 11, "Dos".into())];
    assert_eq!(
        notices.update(&items, 20, instant, false, false).as_deref(),
        Some("2 recordatorios pendientes")
    );
    let one = &items[..1];
    assert!(
        notices
            .update(one, 20, instant + Duration::from_secs(1), false, false)
            .is_none()
    );
    assert_eq!(
        notices
            .update(one, 20, instant + Duration::from_secs(2), false, true)
            .as_deref(),
        Some("1 recordatorio pendiente")
    );
    assert!(
        notices
            .update(one, 20, instant + Duration::from_secs(8), false, false)
            .is_none()
    );
    assert!(
        notices
            .update(one, 20, instant + Duration::from_secs(9), false, false)
            .is_none()
    );
}

#[test]
fn relative_reminders_are_bounded_and_count_from_confirmation() {
    use dynamicbar_native_preview::reminders::after_delay;
    assert_eq!(after_delay(100, 450).unwrap(), 550);
    assert_eq!(after_delay(100, 86400).unwrap(), 86500);
    assert!(after_delay(100, 0).is_err());
    assert!(after_delay(100, 86401).is_err());
    assert!(after_delay(u64::MAX, 1).is_err());
    assert!(after_delay(253_402_300_799, 1).is_err());
}
#[test]
fn closed_notice_is_brief_and_does_not_repeat() {
    let mut notices = Notices::default();
    let now = Instant::now();
    assert!(notices.update(&[], 10, now, false, false).is_none());
    assert!(
        notices
            .update(&[(1, 20, "Uno".into())], 20, now, false, false)
            .is_some()
    );
    assert!(
        notices
            .update(
                &[(1, 20, "Uno".into())],
                26,
                now + Duration::from_secs(6),
                false,
                false
            )
            .is_none()
    );
}
#[test]
fn an_open_panel_is_never_replaced_and_return_groups_pending_items() {
    let now = Instant::now();
    let items = [(1, 10, "Uno".into()), (2, 11, "Dos".into())];
    let mut notices = Notices::default();
    assert!(notices.update(&items, 20, now, true, false).is_none());
    assert!(notices.update(&items, 20, now, false, false).is_none());
    assert!(
        notices
            .update(&items, 20, now, false, true)
            .unwrap()
            .contains('2')
    );
}

#[test]
fn concentration_keeps_due_items_without_replaying_suppressed_notices() {
    use dynamicbar_native_preview::preferences::Preferences;
    let now = Instant::now();
    let quiet = Preferences {
        concentration: true,
        ..Preferences::default()
    };
    let mut notices = Notices::default();
    let items = [(1, 10, "Uno".into()), (2, 11, "Dos".into())];
    assert!(
        notices
            .update(&items, 20, now, !quiet.allow_notice(false), true)
            .is_none()
    );
    assert!(notices.remaining(now).is_none());
    assert_eq!(items.iter().filter(|(_, due, _)| *due <= 20).count(), 2);
    assert!(notices.update(&items, 21, now, false, false).is_none());
    assert!(
        notices
            .update(&items, 21, now, false, true)
            .unwrap()
            .contains('2')
    );
}
