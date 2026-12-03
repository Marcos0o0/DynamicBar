use dynamicbar_native_preview::countdown::{Countdown, Phase, Routine};

#[test]
fn hidden_timer_wakes_near_its_deadline_and_visible_time_stays_live() {
    let mut timer = Countdown::default();
    assert_eq!(timer.wake_delay(100, false, false), None);
    assert_eq!(timer.wake_delay(100, true, true), Some(1000));
    timer.start(125, 100).unwrap();
    assert_eq!(timer.wake_delay(100, false, false), Some(60_000));
    assert_eq!(timer.wake_delay(200, false, false), Some(25_000));
    assert_eq!(timer.wake_delay(224, false, false), Some(1000));
    assert_eq!(timer.wake_delay(100, true, false), Some(1000));
    assert_eq!(timer.wake_delay(100, false, true), Some(1000));
    timer.pause(200);
    assert_eq!(timer.wake_delay(201, false, false), None);
    timer.resume(300);
    assert_eq!(timer.wake_delay(300, false, false), Some(25_000));
    assert!(timer.tick(325));
    assert_eq!(timer.wake_delay(325, false, false), None);
    assert_eq!(timer.wake_delay(325, true, true), Some(1000));
    timer.start_pomodoro(400).unwrap();
    assert_eq!(timer.wake_delay(400, false, false), Some(60_000));
    assert_eq!(timer.wake_delay(1895, false, false), Some(5000));
}

#[test]
fn pomodoro_waits_for_manual_stage_change_and_a_long_break_after_four_rounds() {
    let mut timer = Countdown::default();
    let mut now = 100;
    timer.start_pomodoro(now).unwrap();
    for round in 1..=4 {
        assert_eq!(timer.routine(), Routine::Work);
        assert_eq!(timer.remaining(now), 1500);
        assert!(timer.next_stage(now).is_err());
        now += 1500;
        assert!(timer.tick(now));
        assert_eq!(timer.completed_rounds(), round);
        assert!(!timer.tick(now + 86400));
        assert_eq!(timer.phase, Phase::Finished);
        assert_eq!(timer.completed_rounds(), round);
        now += 86400;
        timer.next_stage(now).unwrap();
        assert_eq!(
            timer.routine(),
            if round == 4 {
                Routine::LongBreak
            } else {
                Routine::ShortBreak
            }
        );
        let length = if round == 4 { 900 } else { 300 };
        assert_eq!(timer.remaining(now), length);
        now += length;
        timer.tick(now);
        timer.next_stage(now).unwrap();
    }
    assert_eq!(timer.routine(), Routine::Work);
    assert_eq!(timer.completed_rounds(), 0);
    timer.cancel();
    assert_eq!(timer, Countdown::default());
}

#[test]
fn pomodoro_pause_resume_preserves_stage_and_completed_rounds() {
    let mut timer = Countdown::default();
    timer.start_pomodoro(100).unwrap();
    timer.tick(1600);
    timer.next_stage(1700).unwrap();
    timer.pause(1800);
    assert_eq!(timer.remaining(99999), 200);
    timer.resume(100000);
    assert_eq!(timer.routine(), Routine::ShortBreak);
    assert_eq!(timer.completed_rounds(), 1);
    assert_eq!(timer.remaining(100050), 150);
    assert_eq!(timer.label(100050), "Descanso · 2:30");
    assert!(!timer.can_restart());
    let before = timer;
    assert!(timer.extend(60, 100050).is_err());
    assert_eq!(timer, before);
}

#[test]
fn extending_and_restarting_preserve_the_original_total_through_pause() {
    let mut timer = Countdown::default();
    timer.start(300, 100).unwrap();
    timer.extend(60, 120).unwrap();
    assert_eq!(timer.remaining(120), 340);
    timer.pause(140);
    timer.extend(300, 9999).unwrap();
    assert_eq!(timer.remaining(9999), 620);
    timer.resume(20000);
    assert!(timer.can_restart());
    timer.restart(20100).unwrap();
    assert_eq!(timer.remaining(20100), 660);
    timer.tick(20760);
    timer.restart(30000).unwrap();
    assert_eq!(timer.remaining(30000), 660);
    let before = timer;
    assert!(timer.extend(86400, 30000).is_err());
    assert_eq!(timer, before);
    assert!(timer.extend(0, 30000).is_err());
    assert!(!timer.can_extend(60, 40000));
    assert!(timer.extend(60, 40000).is_err());
    let before = timer;
    assert!(timer.restart(u64::MAX).is_err());
    assert_eq!(timer, before);
}

#[test]
fn legacy_timer_loads_without_inventing_a_restart_duration() {
    let root = std::env::temp_dir().join(format!("dynamicbar-timer-legacy-{}", std::process::id()));
    assert!(!root.exists());
    std::fs::create_dir(&root).unwrap();
    let mut bytes = b"DBTIMER1".to_vec();
    bytes.push(2);
    bytes.extend(120u64.to_le_bytes());
    std::fs::write(root.join("countdown.db"), bytes).unwrap();
    let mut timer = Countdown::load(&root).unwrap();
    assert_eq!(timer.remaining(10000), 120);
    assert_eq!(timer.routine(), Routine::Timer);
    assert!(!timer.can_restart());
    assert!(timer.restart(10000).is_err());
    timer.resume(10000);
    assert_eq!(timer.remaining(10000), 120);
    timer.save(&root).unwrap();
    assert_eq!(Countdown::load(&root).unwrap(), timer);
    assert_eq!(root.parent().unwrap(), std::env::temp_dir());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn pomodoro_round_trips_each_stage_and_rejects_incoherent_or_truncated_records() {
    let root =
        std::env::temp_dir().join(format!("dynamicbar-pomodoro-file-{}", std::process::id()));
    assert!(!root.exists());
    let mut timer = Countdown::default();
    let mut now = 100;
    timer.start_pomodoro(now).unwrap();
    for _ in 0..4 {
        timer.pause(now + 10);
        timer.save(&root).unwrap();
        assert_eq!(Countdown::load(&root).unwrap(), timer);
        timer.resume(now + 20);
        now += 1510;
        timer.tick(now);
        timer.save(&root).unwrap();
        assert_eq!(Countdown::load(&root).unwrap(), timer);
        let previous = timer;
        assert!(timer.next_stage(u64::MAX).is_err());
        assert_eq!(timer, previous);
        timer.next_stage(now).unwrap();
        timer.save(&root).unwrap();
        assert_eq!(Countdown::load(&root).unwrap(), timer);
        now += timer.remaining(now);
        timer.tick(now);
        timer.next_stage(now).unwrap();
    }
    timer.save(&root).unwrap();
    let good = std::fs::read(root.join("countdown.db")).unwrap();
    assert_eq!(&good[..8], b"DBTIMER2");
    assert_eq!(good.len(), 27);
    for length in [0, 8, 17, 26] {
        std::fs::write(root.join("countdown.db"), &good[..length]).unwrap();
        assert!(Countdown::load(&root).is_err());
    }
    for (offset, value) in [(9, 8), (10, 4), (19, 0), (8, 0)] {
        let mut invalid = good.clone();
        invalid[offset] = value;
        std::fs::write(root.join("countdown.db"), &invalid).unwrap();
        assert!(Countdown::load(&root).is_err());
        assert_eq!(std::fs::read(root.join("countdown.db")).unwrap(), invalid);
    }
    timer.save(&root).unwrap();
    let previous = timer;
    timer.cancel();
    assert!(timer.save(&root.join("countdown.db")).is_err());
    assert_eq!(Countdown::load(&root).unwrap(), previous);
    assert_eq!(root.parent().unwrap(), std::env::temp_dir());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn maximum_duration_and_failed_resume_do_not_modify_the_count() {
    let mut timer = Countdown::default();
    timer.start(86400, 0).unwrap();
    assert!(!timer.can_extend(1, 10));
    let previous = timer;
    assert!(timer.extend(1, 10).is_err());
    assert_eq!(timer, previous);
    timer.pause(100);
    let previous = timer;
    timer.resume(u64::MAX);
    assert_eq!(timer, previous);
    timer.resume(0);
    assert_eq!(timer.remaining(0), 86300);
}

#[test]
fn pausing_after_expiry_reports_completion_once_for_the_notice() {
    let mut timer = Countdown::default();
    timer.start_pomodoro(100).unwrap();
    assert!(!timer.pause(1000));
    timer.resume(1000);
    assert!(timer.pause(1600));
    assert_eq!(timer.phase, Phase::Finished);
    assert_eq!(timer.completed_rounds(), 1);
    assert!(!timer.pause(2000));
    assert!(!timer.tick(2000));
    assert_eq!(timer.completed_rounds(), 1);
}
#[test]
fn custom_duration_accepts_minutes_and_optional_seconds_only() {
    use dynamicbar_native_preview::countdown::parse_duration;
    for (input, seconds) in [
        ("7", 420),
        ("7:30", 450),
        ("0:45", 45),
        ("1440", 86400),
        (" 15 ", 900),
    ] {
        assert_eq!(parse_duration(input), Some(seconds));
    }
    for input in [
        "",
        "0",
        "0:00",
        "1441",
        "1440:01",
        "1:60",
        "1:2",
        "-2",
        "1.5",
        "1:20:30",
        "9999999999999999999999999",
    ] {
        assert_eq!(parse_duration(input), None, "{input}");
    }
}
#[test]
fn start_pause_resume_and_finish_use_deadlines() {
    let mut timer = Countdown::default();
    assert_eq!(timer.phase, Phase::Idle);
    assert!(timer.start(0, 100).is_err());
    assert!(timer.start(86401, 100).is_err());
    timer.start(60, 100).unwrap();
    assert_eq!(timer.remaining(120), 40);
    timer.pause(120);
    assert_eq!(timer.phase, Phase::Paused);
    assert_eq!(timer.remaining(500), 40);
    timer.resume(500);
    assert_eq!(timer.remaining(510), 30);
    assert!(timer.tick(540));
    assert_eq!(timer.phase, Phase::Finished);
    assert!(!timer.tick(541));
    assert_eq!(timer.label(541), "Temporizador terminado");
    timer.cancel();
    assert_eq!(timer.phase, Phase::Idle);
}
#[test]
fn sleep_and_expired_pause_finish_and_format_long_times() {
    let mut timer = Countdown::default();
    timer.start(3661, 0).unwrap();
    assert_eq!(timer.label(0), "Temporizador · 1:01:01");
    timer.pause(4000);
    assert_eq!(timer.phase, Phase::Finished);
    timer.resume(5000);
    assert_eq!(timer.phase, Phase::Finished);
}
#[test]
fn persistence_rejects_corruption_and_separates_profiles() {
    let root = std::env::temp_dir().join(format!("dynamicbar-countdown-{}", std::process::id()));
    assert!(!root.exists());
    let mut timer = Countdown::default();
    timer.start(300, 100).unwrap();
    timer.save(&root).unwrap();
    assert_eq!(Countdown::load(&root).unwrap(), timer);
    let valid = std::fs::read(root.join("countdown.db")).unwrap();
    let mut trailing = valid.clone();
    trailing.push(0);
    std::fs::write(root.join("countdown.db"), trailing).unwrap();
    assert!(Countdown::load(&root).is_err());
    let mut invalid = valid.clone();
    invalid[8] = 9;
    std::fs::write(root.join("countdown.db"), invalid).unwrap();
    assert!(Countdown::load(&root).is_err());
    std::fs::write(root.join("countdown.db"), valid).unwrap();
    timer.pause(150);
    timer.save(&root).unwrap();
    let mut resumed = Countdown::load(&root).unwrap();
    assert_eq!(resumed.phase, Phase::Paused);
    assert_eq!(resumed.remaining(10000), 250);
    resumed.resume(10000);
    resumed.save(&root).unwrap();
    let mut restored = Countdown::load(&root).unwrap();
    assert!(restored.tick(20000));
    restored.save(&root).unwrap();
    assert_eq!(Countdown::load(&root).unwrap().phase, Phase::Finished);
    restored.cancel();
    restored.save(&root).unwrap();
    assert_eq!(Countdown::load(&root).unwrap(), Countdown::default());
    assert_eq!(
        Countdown::load(&root.join("demo")).unwrap(),
        Countdown::default()
    );
    std::fs::write(root.join("countdown.db"), b"broken").unwrap();
    assert!(Countdown::load(&root).is_err());
    assert!(root.starts_with(std::env::temp_dir()));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_save_preserves_previous_file_and_invalid_start_keeps_state() {
    let root =
        std::env::temp_dir().join(format!("dynamicbar-countdown-save-{}", std::process::id()));
    assert!(!root.exists());
    let mut timer = Countdown::default();
    timer.start(60, 100).unwrap();
    timer.save(&root).unwrap();
    let old = timer;
    assert!(timer.start(0, 200).is_err());
    assert_eq!(timer, old);
    assert!(timer.start(60, u64::MAX).is_err());
    assert_eq!(timer, old);
    timer.cancel();
    assert!(timer.save(&root.join("countdown.db")).is_err());
    assert_eq!(Countdown::load(&root).unwrap(), old);
    std::fs::remove_dir_all(root).unwrap();
}
