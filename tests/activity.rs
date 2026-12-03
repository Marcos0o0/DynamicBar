use dynamicbar_native_preview::{activity, countdown::Countdown};

#[test]
fn empty_header_has_no_extra_control_and_pending_count_remains_readable() {
    let timer = Countdown::default();
    assert!(activity::caption(timer, 0, 100).is_none());
    for (count, expected) in [
        (1, "1 recordatorio pendiente"),
        (120, "120 recordatorios pendientes"),
    ] {
        let caption = activity::caption(timer, count, 100).unwrap();
        assert_eq!(caption, expected);
        assert_eq!(activity::text(&caption), format!("{count} pend."));
    }
}

#[test]
fn timer_and_pending_coexist_without_losing_the_accessible_description() {
    let mut timer = Countdown::default();
    timer.start(300, 100).unwrap();
    let caption = activity::caption(timer, 2, 101).unwrap();
    assert_eq!(caption, "Temporizador · 4:59 · 2 recordatorios pendientes");
    assert_eq!(activity::text(&caption), "4:59");
    timer.pause(102);
    let caption = activity::caption(timer, 1, 500).unwrap();
    assert_eq!(caption, "En pausa · 4:58 · 1 recordatorio pendiente");
    assert_eq!(activity::text(&caption), "Ⅱ 4:58");
    timer.resume(500);
    timer.tick(1000);
    let caption = activity::caption(timer, 1, 1000).unwrap();
    assert_eq!(caption, "Temporizador terminado · 1 recordatorio pendiente");
    assert_eq!(activity::text(&caption), "Terminado");
    timer.cancel();
    assert_eq!(
        activity::caption(timer, 1, 1000).unwrap(),
        "1 recordatorio pendiente"
    );
}

#[test]
fn long_timer_keeps_hours_and_does_not_get_confused_with_pending_count() {
    let mut timer = Countdown::default();
    timer.start(86400, 0).unwrap();
    let caption = activity::caption(timer, 120, 0).unwrap();
    assert_eq!(activity::text(&caption), "24:00:00");
    timer.pause(0);
    assert_eq!(
        activity::text(&activity::caption(timer, 0, 0).unwrap()),
        "Ⅱ 24:00:00"
    );
}

#[test]
fn pomodoro_and_break_keep_pause_and_finish_legible() {
    let mut timer = Countdown::default();
    timer.start_pomodoro(100).unwrap();
    assert_eq!(
        activity::text(&activity::caption(timer, 0, 100).unwrap()),
        "25:00"
    );
    timer.pause(160);
    assert_eq!(
        activity::text(&activity::caption(timer, 2, 500).unwrap()),
        "Ⅱ 24:00"
    );
    timer.resume(500);
    timer.tick(1940);
    assert_eq!(
        activity::text(&activity::caption(timer, 1, 1940).unwrap()),
        "Terminado"
    );
    timer.next_stage(2000).unwrap();
    assert_eq!(
        activity::text(&activity::caption(timer, 1, 2000).unwrap()),
        "5:00"
    );
    timer.pause(2000);
    assert_eq!(
        activity::text(&activity::caption(timer, 0, 2000).unwrap()),
        "Ⅱ 5:00"
    );
    timer.resume(2100);
    timer.tick(2400);
    assert_eq!(
        activity::text(&activity::caption(timer, 0, 2400).unwrap()),
        "Terminado"
    );
}
