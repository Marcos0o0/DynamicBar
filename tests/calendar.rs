#![cfg(windows)]
use dynamicbar_native_preview::calendar::{DueError, resolve_due};
use windows::Win32::{
    Foundation::SYSTEMTIME,
    System::Time::{DYNAMIC_TIME_ZONE_INFORMATION, TIME_ZONE_INFORMATION},
};
fn local(month: u16, day: u16, hour: u16, minute: u16) -> SYSTEMTIME {
    SYSTEMTIME {
        wYear: 2026,
        wMonth: month,
        wDay: day,
        wHour: hour,
        wMinute: minute,
        ..Default::default()
    }
}
fn registered_zone(
    mut zone: DYNAMIC_TIME_ZONE_INFORMATION,
    name: &str,
) -> DYNAMIC_TIME_ZONE_INFORMATION {
    for (slot, unit) in zone.TimeZoneKeyName.iter_mut().zip(name.encode_utf16()) {
        *slot = unit;
    }
    zone
}
#[test]
fn fixed_offset_converts_to_utc_and_rejects_past_times() {
    let zone = registered_zone(
        DYNAMIC_TIME_ZONE_INFORMATION {
            Bias: 240,
            ..Default::default()
        },
        "SA Western Standard Time",
    );
    let rules = TIME_ZONE_INFORMATION {
        Bias: 240,
        ..Default::default()
    };
    let due = resolve_due(local(11, 27, 12, 30), &zone, &rules, 0).unwrap();
    assert_eq!(due, 1795797000);
    assert_eq!(
        resolve_due(local(11, 27, 12, 30), &zone, &rules, due),
        Err(DueError::Past)
    );
    assert_eq!(
        resolve_due(local(2, 30, 12, 0), &zone, &rules, 0),
        Err(DueError::Invalid)
    );
}
#[test]
fn nonexistent_and_ambiguous_local_hours_are_rejected() {
    let daylight = SYSTEMTIME {
        wMonth: 3,
        wDay: 2,
        wDayOfWeek: 0,
        wHour: 2,
        ..Default::default()
    };
    let standard = SYSTEMTIME {
        wMonth: 11,
        wDay: 1,
        wDayOfWeek: 0,
        wHour: 2,
        ..Default::default()
    };
    let zone = registered_zone(
        DYNAMIC_TIME_ZONE_INFORMATION {
            Bias: 300,
            DaylightBias: -60,
            DaylightDate: daylight,
            StandardDate: standard,
            ..Default::default()
        },
        "Eastern Standard Time",
    );
    let rules = TIME_ZONE_INFORMATION {
        Bias: 300,
        DaylightBias: -60,
        DaylightDate: daylight,
        StandardDate: standard,
        ..Default::default()
    };
    assert_eq!(
        resolve_due(local(3, 8, 2, 30), &zone, &rules, 0),
        Err(DueError::Invalid)
    );
    assert_eq!(
        resolve_due(local(11, 1, 1, 30), &zone, &rules, 0),
        Err(DueError::Ambiguous)
    );
    assert!(resolve_due(local(11, 1, 3, 0), &zone, &rules, 0).is_ok());
}

#[test]
fn actual_windows_zone_round_trips_a_future_reminder() {
    let due = 2_000_000_000;
    let local = dynamicbar_native_preview::calendar::local_from_unix(due).unwrap();
    assert_eq!(
        dynamicbar_native_preview::calendar::local_due(local, 0).unwrap(),
        due
    );
}

#[test]
fn calendar_shortcuts_cross_months_years_and_leap_days_without_changing_utc() {
    use dynamicbar_native_preview::calendar::date_after;
    let base = SYSTEMTIME {
        wYear: 2026,
        wMonth: 12,
        wDay: 31,
        wHour: 23,
        wMinute: 59,
        ..Default::default()
    };
    let next = date_after(base, 1).unwrap();
    assert_eq!(
        (next.wYear, next.wMonth, next.wDay, next.wHour, next.wMinute),
        (2027, 1, 1, 0, 0)
    );
    let week = date_after(base, 7).unwrap();
    assert_eq!((week.wYear, week.wMonth, week.wDay), (2027, 1, 7));
    let leap = date_after(
        SYSTEMTIME {
            wYear: 2028,
            wMonth: 2,
            wDay: 28,
            ..Default::default()
        },
        1,
    )
    .unwrap();
    assert_eq!((leap.wMonth, leap.wDay), (2, 29));
    assert_eq!(
        date_after(
            SYSTEMTIME {
                wYear: 2026,
                wMonth: 2,
                wDay: 30,
                ..Default::default()
            },
            1
        ),
        Err(DueError::Invalid)
    );
    assert_eq!(
        date_after(
            SYSTEMTIME {
                wYear: 9999,
                wMonth: 12,
                wDay: 31,
                ..Default::default()
            },
            1
        ),
        Err(DueError::Invalid)
    );
}
