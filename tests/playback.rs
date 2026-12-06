use dynamicbar_native_preview::playback::{
    PlaybackClock, TimelineSample, format_media_time, select_source,
};
use std::time::{Duration, Instant};

fn sample() -> TimelineSample {
    TimelineSample {
        start: 0,
        end: 2_000_000_000,
        position: 200_000_000,
        updated_utc: 1_000_000_000,
        observed_utc: 1_050_000_000,
        playing: true,
        rate: Some(1.0),
    }
}
#[test]
fn old_windows_anchor_is_advanced_once_then_uses_monotonic_time() {
    let now = Instant::now();
    let clock = PlaybackClock::sync(None, sample(), now).unwrap();
    assert_eq!(clock.position(now), (250_000_000, 2_000_000_000));
    assert_eq!(clock.position(now + Duration::from_secs(3)).0, 280_000_000);
}
#[test]
fn pause_and_resume_without_a_new_anchor_do_not_jump_back_or_count_paused_time() {
    let now = Instant::now();
    let original = sample();
    let running = PlaybackClock::sync(None, original, now).unwrap();
    let mut paused = original;
    paused.playing = false;
    paused.observed_utc += 30_000_000;
    let frozen = PlaybackClock::sync(Some(&running), paused, now + Duration::from_secs(3)).unwrap();
    assert_eq!(
        frozen.position(now + Duration::from_secs(20)).0,
        280_000_000
    );
    let resumed =
        PlaybackClock::sync(Some(&frozen), original, now + Duration::from_secs(20)).unwrap();
    assert_eq!(
        resumed.position(now + Duration::from_secs(22)).0,
        300_000_000
    );
}
#[test]
fn a_seek_replaces_the_anchor_and_rate_zero_freezes() {
    let now = Instant::now();
    let clock = PlaybackClock::sync(None, sample(), now).unwrap();
    let mut seek = sample();
    seek.position = 900_000_000;
    seek.updated_utc = seek.observed_utc;
    seek.rate = Some(0.0);
    let clock = PlaybackClock::sync(Some(&clock), seek, now).unwrap();
    assert_eq!(clock.position(now + Duration::from_secs(4)).0, 900_000_000);
    assert!(!clock.advancing(now));
}
#[test]
fn invalid_rates_and_future_dates_never_extrapolate() {
    let now = Instant::now();
    for rate in [
        None,
        Some(0.0),
        Some(-1.0),
        Some(f64::NAN),
        Some(f64::INFINITY),
    ] {
        let mut s = sample();
        s.rate = rate;
        assert_eq!(
            PlaybackClock::sync(None, s, now)
                .unwrap()
                .position(now + Duration::from_secs(2))
                .0,
            200_000_000
        );
    }
    let mut s = sample();
    s.updated_utc = s.observed_utc + 1;
    assert!(!PlaybackClock::sync(None, s, now).unwrap().advancing(now));
}
#[test]
fn end_of_track_stops_the_clock_and_empty_duration_is_unknown() {
    let now = Instant::now();
    let clock = PlaybackClock::sync(None, sample(), now).unwrap();
    let end = now + Duration::from_secs(500);
    assert_eq!(clock.position(end), (2_000_000_000, 2_000_000_000));
    assert!(!clock.advancing(end));
    let mut s = sample();
    s.end = s.start;
    assert!(PlaybackClock::sync(None, s, now).is_none());
}
#[test]
fn manual_selection_never_falls_back_to_a_different_player() {
    assert_eq!(select_source(None, Some(2), &[1, 2]), Some(2));
    assert_eq!(select_source(Some(1), Some(2), &[1, 2]), Some(1));
    assert_eq!(select_source(Some(1), Some(2), &[2]), None);
    assert_eq!(select_source(Some(1), Some(2), &[1, 2]), Some(1));
}
#[test]
fn time_labels_use_100ns_ticks() {
    assert_eq!(format_media_time(1_040_000_000), "1:44");
    assert_eq!(format_media_time(36_610_000_000), "1:01:01");
}

#[test]
fn duplicate_timeline_events_do_not_double_count_elapsed_time() {
    let now = Instant::now();
    let running = PlaybackClock::sync(None, sample(), now).unwrap();
    let mut repeated = sample();
    repeated.observed_utc += 20_000_000;
    let clock =
        PlaybackClock::sync(Some(&running), repeated, now + Duration::from_secs(2)).unwrap();
    assert_eq!(clock.position(now + Duration::from_secs(4)).0, 290_000_000);
}

#[test]
fn playback_speed_changes_preserve_the_current_position() {
    let now = Instant::now();
    let running = PlaybackClock::sync(None, sample(), now).unwrap();
    let mut faster = sample();
    faster.rate = Some(2.0);
    let clock = PlaybackClock::sync(Some(&running), faster, now + Duration::from_secs(2)).unwrap();
    assert_eq!(clock.position(now + Duration::from_secs(4)).0, 310_000_000);
}
#[test]
fn apple_music_artist_removes_only_the_matching_album_suffix() {
    use dynamicbar_native_preview::playback::metadata_artist;
    let apple = "AppleInc.AppleMusicWin_nzyj5cx40ttqa!App";
    assert_eq!(
        metadata_artist(
            "Animal",
            "KATSEYE — Animal - Single",
            "Animal - Single",
            apple
        ),
        "KATSEYE"
    );
    assert_eq!(
        metadata_artist("Animal", "KATSEYE — Animal - Single", "", apple),
        "KATSEYE"
    );
    assert_eq!(
        metadata_artist("Animal", "Artist — Name", "Different album", apple),
        "Artist — Name"
    );
    assert_eq!(
        metadata_artist("Animal", "Artist — Name", "Name", "Spotify"),
        "Artist — Name"
    );
    assert_eq!(
        metadata_artist("Animal", "KATSEYE", "Animal - Single", apple),
        "KATSEYE"
    );
}
