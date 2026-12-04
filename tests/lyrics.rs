use dynamicbar_native_preview::lyrics::{Lyrics, Song, query, same_metadata};

#[test]
fn surrounding_lines_follow_the_clock_and_leave_missing_neighbors_empty() {
    let lyrics = Lyrics::parse("[00:01]Uno\n[00:03]Dos\n[00:05]Tres").unwrap();
    let before = lyrics.context_with_timing(0, Default::default());
    assert_eq!(
        (before.previous, before.current, before.next),
        (None, None, Some("Uno"))
    );
    let first = lyrics.context_with_timing(10_000_000, Default::default());
    assert_eq!(
        (first.previous, first.current, first.next),
        (None, Some("Uno"), Some("Dos"))
    );
    let middle = lyrics.context_with_timing(30_000_000, Default::default());
    assert_eq!(
        (middle.previous, middle.current, middle.next),
        (Some("Uno"), Some("Dos"), Some("Tres"))
    );
    let last = lyrics.context_with_timing(50_000_000, Default::default());
    assert_eq!(
        (last.previous, last.current, last.next),
        (Some("Dos"), Some("Tres"), None)
    );
    assert_eq!(
        lyrics.context_with_timing(10_000_000, Default::default()),
        first
    );
}

#[test]
fn surrounding_lines_keep_instrumental_gaps_and_compose_both_offsets() {
    use dynamicbar_native_preview::lyrics::Timing;
    let lyrics = Lyrics::parse("[offset:500]\n[00:02]Uno\n[00:03]\n[00:05]Dos").unwrap();
    let mut timing = Timing::default();
    timing.adjust(500);
    let gap = lyrics.context_with_timing(20_000_000, timing);
    assert_eq!(
        (gap.previous, gap.current, gap.next),
        (Some("Uno"), None, Some("Dos"))
    );
    assert_eq!(
        lyrics.context_with_timing(40_000_000, timing).current,
        Some("Dos")
    );
    assert_eq!(lyrics.current_with_timing(20_000_000, timing), None);
}

#[test]
fn surrounding_lines_do_not_offer_discarded_duplicate_timestamp_entries() {
    let lyrics = Lyrics::parse("[00:01]Anterior\n[00:02]Descartada\n[00:02]Actual\n[00:03]Descartada también\n[00:03]Siguiente").unwrap();
    let context = lyrics.context_with_timing(20_000_000, Default::default());
    assert_eq!(
        (context.previous, context.current, context.next),
        (Some("Anterior"), Some("Actual"), Some("Siguiente"))
    );
}

#[test]
fn panel_text_distinguishes_lookup_gap_and_unavailable_without_inventing_a_line() {
    use dynamicbar_native_preview::lyrics::panel_text;
    assert_eq!(
        panel_text(None, false, false, false, false),
        "Reproduce música para ver la letra"
    );
    assert_eq!(
        panel_text(Some("Actual 🎵"), true, false, false, true),
        "Actual 🎵"
    );
    assert_eq!(
        panel_text(None, true, true, false, false),
        "Buscando la letra sincronizada…"
    );
    assert_eq!(
        panel_text(None, true, false, true, false),
        "La consulta se reintentará en unos segundos"
    );
    assert_eq!(
        panel_text(None, true, false, false, true),
        "Sin línea en este momento"
    );
    assert_eq!(
        panel_text(None, true, false, false, false),
        "No hay letra sincronizada disponible"
    );
    assert_eq!(
        panel_text(Some("Anterior"), false, false, false, true),
        "Reproduce música para ver la letra"
    );
    assert_eq!(
        panel_text(Some(""), true, false, false, true),
        "Sin línea en este momento"
    );
}

#[test]
fn manual_timing_offset_is_bounded_and_never_wraps_the_song_clock() {
    use dynamicbar_native_preview::lyrics::Timing;
    let mut timing = Timing::default();
    assert_eq!(timing.position(1_000_000), 1_000_000);
    timing.adjust(500);
    assert_eq!(timing.milliseconds(), 500);
    assert_eq!(timing.position(1_000_000), 6_000_000);
    timing.adjust(-1000);
    assert_eq!(timing.position(1_000_000), 0);
    timing.adjust(i32::MAX);
    assert_eq!(timing.milliseconds(), 5000);
    assert_eq!(timing.position(u64::MAX), u64::MAX);
    timing.adjust(i32::MIN);
    assert_eq!(timing.milliseconds(), -5000);
    timing = Timing::default();
    assert_eq!(timing.milliseconds(), 0);
}

#[test]
fn only_current_line_is_returned_and_empty_markers_clear_it() {
    let lrc =
        Lyrics::parse("[ar:Demo]\n[00:02.00]Primera línea\n[00:04.500]Segunda 🎵\n[00:06.00]\n")
            .unwrap();
    assert_eq!(lrc.current(19_999_999), None);
    assert_eq!(lrc.current(20_000_000), Some("Primera línea"));
    assert_eq!(lrc.current(44_999_999), Some("Primera línea"));
    assert_eq!(lrc.current(45_000_000), Some("Segunda 🎵"));
    assert_eq!(lrc.current(60_000_000), None);
    assert_eq!(lrc.current(21_000_000), Some("Primera línea"));
}
#[test]
fn repeated_tags_are_sorted_and_never_return_two_lines() {
    let lrc = Lyrics::parse("[00:05][00:01.2]Repetida\n[00:03.12]Medio\n[00:05.00]Final").unwrap();
    assert_eq!(lrc.current(12_000_000), Some("Repetida"));
    assert_eq!(lrc.current(31_200_000), Some("Medio"));
    assert_eq!(lrc.current(50_000_000), Some("Final"));
}
#[test]
fn source_offsets_apply_to_every_line_even_when_declared_at_the_end() {
    for source in [
        "[offset:+500]\n[00:02]Primera\n[00:03]\n[00:04]Última",
        "[00:02]Primera\n[00:03]\n[00:04]Última\n[offset:500]",
    ] {
        let lyrics = Lyrics::parse(source).unwrap();
        assert_eq!(lyrics.current(14_999_999), None);
        assert_eq!(lyrics.current(15_000_000), Some("Primera"));
        assert_eq!(lyrics.current(25_000_000), None);
        assert_eq!(lyrics.current(35_000_000), Some("Última"));
        assert_eq!(lyrics.current(15_000_000), Some("Primera"));
    }
    let delayed = Lyrics::parse("[offset:-500]\n[00:00]Inicio\n[00:02]Siguiente").unwrap();
    assert_eq!(delayed.current(0), None);
    assert_eq!(delayed.current(4_999_999), None);
    assert_eq!(delayed.current(5_000_000), Some("Inicio"));
    assert_eq!(delayed.current(24_999_999), Some("Inicio"));
    assert_eq!(delayed.current(25_000_000), Some("Siguiente"));
}

#[test]
fn source_offsets_preserve_order_across_zero_and_reject_ambiguous_or_overflowing_values() {
    let lyrics = Lyrics::parse("[00:05]Actual\n[00:01]Pasada\n[offset:5000]").unwrap();
    assert_eq!(lyrics.current(0), Some("Actual"));
    assert_eq!(lyrics.current(u64::MAX), Some("Actual"));
    let blank = Lyrics::parse("[00:01]Pasada\n[00:02]\n[offset:5000]").unwrap();
    assert_eq!(blank.current(0), None);
    assert!(Lyrics::parse("[offset:500]\n[offset:+500]\n[00:01]Actual").is_some());
    for offset in [
        "",
        "+",
        "NaN",
        "0.5",
        "500]resto",
        "9223372036854775807",
        "-9223372036854775808",
    ] {
        assert!(Lyrics::parse(&format!("[offset:{offset}]\n[00:01]Actual")).is_none());
    }
    assert!(Lyrics::parse("[offset:500]\n[00:01]Actual\n[offset:0]").is_none());
}

#[test]
fn leading_encoding_marker_preserves_the_first_line_and_offset_header() {
    let lyrics = Lyrics::parse("\u{feff}[00:01]Primera 🎵\r\n[00:02]Segunda").unwrap();
    assert_eq!(lyrics.current(10_000_000), Some("Primera 🎵"));
    assert_eq!(lyrics.current(20_000_000), Some("Segunda"));
    let offset = Lyrics::parse("\u{feff}[offset:+500]\r\n[00:01]Primera").unwrap();
    assert_eq!(offset.current(4_999_999), None);
    assert_eq!(offset.current(5_000_000), Some("Primera"));
}

#[test]
fn manual_timing_composes_with_source_offset_without_replacing_it() {
    use dynamicbar_native_preview::lyrics::Timing;
    let lyrics = Lyrics::parse("[offset:500]\n[00:02]Actual").unwrap();
    let mut timing = Timing::default();
    timing.adjust(500);
    assert_eq!(lyrics.current_with_timing(9_999_999, timing), None);
    assert_eq!(
        lyrics.current_with_timing(10_000_000, timing),
        Some("Actual")
    );
    timing = Timing::default();
    assert_eq!(lyrics.current_with_timing(10_000_000, timing), None);
    assert_eq!(
        lyrics.current_with_timing(15_000_000, timing),
        Some("Actual")
    );
    let early = Lyrics::parse("[offset:500]\n[00:00.2]Inicio").unwrap();
    timing.adjust(-500);
    assert_eq!(early.current_with_timing(0, timing), None);
    assert_eq!(early.current_with_timing(2_000_000, timing), Some("Inicio"));
    assert_eq!(early.current_with_timing(u64::MAX, timing), Some("Inicio"));
}

#[test]
fn malformed_unsynced_and_unsupported_timing_never_become_lyrics() {
    for text in [
        "Solo texto",
        "[00:99]Mal",
        "[nan:02]Mal",
        "[00:01]Texto\n[offset:invalid]",
        "[00:01]<00:01.00>Palabra",
        "[00:01]   ",
    ] {
        assert!(Lyrics::parse(text).is_none(), "{text}");
    }
}
#[test]
fn metadata_must_match_title_artist_and_duration() {
    let song = Song {
        generation: 7,
        title: "Tema áñ".into(),
        artist: "Artista".into(),
        duration: 197,
    };
    assert!(same_metadata(&song, " tema ÁÑ ", "ARTISTA", 198.9));
    assert!(!same_metadata(&song, "Otro tema", "Artista", 197.0));
    assert!(!same_metadata(&song, "Tema áñ", "Otro", 197.0));
    assert!(!same_metadata(&song, "Tema áñ", "Artista", 200.0));
    assert!(!same_metadata(&song, "Tema áñ", "Artista", f64::NAN));
}

#[test]
fn query_encodes_metadata_as_utf8_without_injecting_parameters() {
    let song = Song {
        generation: 1,
        title: "á &?#".into(),
        artist: "A/B".into(),
        duration: 197,
    };
    assert_eq!(
        query(&song),
        "/api/get?track_name=%C3%A1%20%26%3F%23&artist_name=A%2FB&duration=197"
    );
}

#[test]
fn retry_is_delayed_and_used_only_once() {
    use dynamicbar_native_preview::lyrics::LookupRetry;
    use std::time::{Duration, Instant};
    let now = Instant::now();
    let mut retry = LookupRetry::default();
    assert!(retry.failed(now, true));
    assert!(retry.waiting());
    assert!(!retry.take_due(now + Duration::from_secs(14)));
    assert!(retry.take_due(now + Duration::from_secs(15)));
    assert!(!retry.waiting());
    assert!(!retry.take_due(now + Duration::from_secs(30)));
    assert!(!retry.failed(now + Duration::from_secs(31), true));
    assert!(!retry.waiting());
}

#[test]
fn definitive_results_and_track_changes_cancel_retry() {
    use dynamicbar_native_preview::lyrics::LookupRetry;
    use std::time::{Duration, Instant};
    let now = Instant::now();
    let mut retry = LookupRetry::default();
    assert!(!retry.failed(now, false));
    assert!(!retry.waiting());
    assert!(retry.failed(now, true));
    assert!(!retry.failed(now, false));
    assert!(!retry.take_due(now + Duration::from_secs(30)));
    retry = LookupRetry::default();
    assert!(!retry.take_due(now + Duration::from_secs(30)));
    assert!(retry.failed(now, true));
}

#[test]
fn timing_history_restores_only_matching_songs_and_reset_removes_the_adjustment() {
    use dynamicbar_native_preview::lyrics::{Timing, TimingHistory};
    let song = Song {
        generation: 1,
        title: "Tema".into(),
        artist: "Artista".into(),
        duration: 197,
    };
    let mut history = TimingHistory::default();
    let mut timing = Timing::default();
    timing.adjust(500);
    history.remember(&song, timing);
    let revisited = Song {
        generation: 99,
        title: " TEMA ".into(),
        artist: " artista ".into(),
        ..song.clone()
    };
    assert_eq!(history.get(&revisited).milliseconds(), 500);
    assert_eq!(
        history
            .get(&Song {
                duration: 198,
                ..song.clone()
            })
            .milliseconds(),
        0
    );
    assert_eq!(
        history
            .get(&Song {
                artist: "Otra".into(),
                ..song.clone()
            })
            .milliseconds(),
        0
    );
    history.remember(&revisited, Timing::default());
    assert_eq!(history.get(&song).milliseconds(), 0);
}

#[test]
fn timing_history_retains_sixteen_recently_used_adjustments() {
    use dynamicbar_native_preview::lyrics::{Timing, TimingHistory};
    let song = |index| Song {
        generation: index,
        title: format!("Tema {index}"),
        artist: "Demo".into(),
        duration: 60,
    };
    let mut history = TimingHistory::default();
    let mut timing = Timing::default();
    timing.adjust(-500);
    for index in 0..16 {
        history.remember(&song(index), timing);
    }
    assert_eq!(history.get(&song(0)).milliseconds(), -500);
    history.remember(&song(16), timing);
    assert_eq!(history.get(&song(1)).milliseconds(), 0);
    assert_eq!(history.get(&song(0)).milliseconds(), -500);
    assert_eq!(history.get(&song(16)).milliseconds(), -500);
}
