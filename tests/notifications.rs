use dynamicbar_native_preview::notifications::{History, Notice};
use std::time::{Duration, Instant};

fn notice(id: u32, app: &str) -> Notice {
    Notice {
        id,
        created: i64::from(id),
        app_id: app.into(),
        app: app.into(),
        title: format!("Título {id}"),
        body: "Contenido privado".into(),
    }
}
#[test]
fn preview_identity_expires_with_private_preview() {
    let now = Instant::now();
    let mut h = History::default();
    h.ingest(vec![], now, false);
    h.ingest(vec![notice(1, "Chat")], now, false);
    assert_eq!(h.preview_app_id(now), Some("Chat"));
    assert_eq!(h.preview_app_id(now + Duration::from_secs(5)), None);
    h.dismiss_preview();
    assert_eq!(h.preview_app_id(now), None);
}
#[test]
fn unchanged_snapshots_and_muted_notices_need_no_list_refresh() {
    let now = Instant::now();
    let mut history = History::default();
    assert!(!history.ingest(vec![notice(1, "Correo")], now, true));
    assert!(history.ingest(vec![notice(1, "Correo"), notice(2, "Correo")], now, true));
    assert!(!history.ingest(vec![notice(1, "Correo"), notice(2, "Correo")], now, true));
    history.mute("Chat");
    assert!(!history.ingest(vec![notice(2, "Correo"), notice(3, "Chat")], now, true));
    assert_eq!(history.entries.len(), 1);
    assert!(history.ingest(vec![notice(2, "Correo"), notice(4, "Correo")], now, true));
    assert_eq!(history.entries.len(), 2);
}

#[test]
fn preview_deadline_keeps_its_original_expiry_and_stops_when_dismissed() {
    let now = Instant::now();
    let mut history = History::default();
    assert_eq!(history.preview_delay(now), None);
    history.ingest(vec![], now, false);
    history.ingest(vec![notice(1, "Correo")], now, false);
    assert_eq!(history.preview_delay(now), Some(5000));
    history.ingest(
        vec![notice(1, "Correo"), notice(2, "Correo")],
        now + Duration::from_secs(4),
        false,
    );
    assert_eq!(
        history.preview_delay(now + Duration::from_secs(4)),
        Some(1001)
    );
    assert!(
        history
            .preview_delay(now + Duration::from_micros(4_999_500))
            .is_some()
    );
    assert_eq!(history.preview_delay(now + Duration::from_secs(5)), None);
    assert_eq!(history.preview_delay(now + Duration::from_secs(50)), None);
    history.ingest(
        vec![notice(3, "Otra")],
        now + Duration::from_secs(51),
        false,
    );
    assert!(
        history
            .preview_delay(now + Duration::from_secs(51))
            .is_some()
    );
    history.dismiss_preview();
    assert_eq!(history.preview_delay(now + Duration::from_secs(51)), None);
    history.ingest(
        vec![notice(4, "Silenciada")],
        now + Duration::from_secs(52),
        true,
    );
    assert_eq!(history.preview_delay(now + Duration::from_secs(52)), None);
}
#[test]
fn activation_ignores_old_and_clear_does_not_replay_the_baseline() {
    let now = Instant::now();
    let mut h = History::default();
    h.ingest(vec![notice(1, "Correo")], now, false);
    assert!(h.entries.is_empty());
    h.ingest(vec![notice(1, "Correo"), notice(2, "Correo")], now, false);
    assert_eq!(h.unread(), 1);
    assert_eq!(
        h.preview(now).unwrap(),
        ("Correo".into(), "Nueva notificación".into())
    );
    h.clear();
    h.ingest(vec![notice(2, "Correo")], now, false);
    assert_eq!(h.unread(), 0);
    assert!(h.entries.is_empty());
}
#[test]
fn previews_expire_without_extending_and_suppressed_messages_never_replay() {
    let now = Instant::now();
    let mut h = History::default();
    h.ingest(vec![], now, false);
    h.ingest(vec![notice(1, "Chat")], now, false);
    h.ingest(
        vec![notice(1, "Chat"), notice(2, "Chat")],
        now + Duration::from_secs(4),
        false,
    );
    assert!(h.preview(now + Duration::from_secs(5)).is_none());
    h.ingest(vec![notice(3, "Chat")], now + Duration::from_secs(20), true);
    assert_eq!(h.unread(), 3);
    h.ingest(
        vec![notice(3, "Chat")],
        now + Duration::from_secs(40),
        false,
    );
    assert!(h.preview(now + Duration::from_secs(40)).is_none());
    h.ingest(
        vec![notice(4, "Chat")],
        now + Duration::from_secs(51),
        false,
    );
    assert!(h.preview(now + Duration::from_secs(51)).is_some());
    h.read_all();
    assert_eq!(h.unread(), 0);
    assert!(h.preview(now + Duration::from_secs(51)).is_none());
}
#[test]
fn history_is_bounded_and_muting_does_not_modify_other_apps() {
    let now = Instant::now();
    let mut h = History::default();
    h.ingest(vec![], now, false);
    for id in 1..=30 {
        h.ingest(vec![notice(id, "A")], now, false);
    }
    assert_eq!(h.entries.len(), 20);
    assert_eq!(h.entries[0].notice.id, 30);
    h.mute("A");
    assert_eq!(h.unread(), 0);
    h.ingest(vec![notice(31, "A"), notice(32, "B")], now, false);
    assert_eq!(h.entries.len(), 1);
    h.private = false;
    assert_eq!(h.preview(now).unwrap().1, "Título 32");
    h.dismiss(32, "B", 32);
    assert_eq!(h.unread(), 0);
}

#[test]
fn older_items_entering_a_bounded_snapshot_are_not_replayed_as_new() {
    let now = Instant::now();
    let mut h = History::default();
    h.ingest(
        (1..=200).map(|id| notice(id, "Correo")).collect(),
        now,
        false,
    );
    h.ingest(
        (1..=199).map(|id| notice(id, "Correo")).collect(),
        now,
        false,
    );
    assert!(h.entries.is_empty());
    h.ingest(vec![notice(201, "Correo"), notice(1, "Correo")], now, false);
    assert_eq!(h.entries.len(), 1);
    assert_eq!(h.entries[0].notice.id, 201);
}

#[test]
fn body_text_includes_separators_inside_its_budget() {
    use dynamicbar_native_preview::notifications::bounded_body;
    assert_eq!(
        bounded_body(["🎵".repeat(500), "otro".into()])
            .chars()
            .count(),
        500
    );
    assert_eq!(
        bounded_body(["a".repeat(499), "dos".into(), "tres".into()])
            .chars()
            .count(),
        500
    );
    assert_eq!(bounded_body(["uno".into(), "dos".into()]), "uno\ndos");
}

#[test]
fn search_respects_privacy_and_unread_filter_does_not_change_history() {
    let now = Instant::now();
    let mut h = History::default();
    h.ingest(vec![], now, true);
    h.ingest(vec![notice(1, "Correo"), notice(2, "Chat")], now, true);
    assert_eq!(h.matching("CORREO", false).len(), 1);
    assert!(h.matching("Contenido", false).is_empty());
    assert!(h.matching("Título", false).is_empty());
    h.private = false;
    assert_eq!(h.matching("correo privado", false).len(), 1);
    assert_eq!(h.matching("Título 2", false)[0].notice.id, 2);
    assert!(h.mark(2, "Chat", 2, false));
    assert_eq!(h.unread(), 1);
    assert_eq!(h.matching("", true).len(), 1);
    assert_eq!(h.entries.len(), 2);
    assert!(h.mark(2, "Chat", 2, true));
    assert_eq!(h.unread(), 2);
    assert!(!h.mark(2, "Chat", 3, false));
    assert_eq!(h.unread(), 2);
    assert!(h.preview(now).is_none());
}

#[test]
fn saving_a_notice_produces_plain_bounded_text_without_a_side_effect() {
    let n = notice(1, "Correo");
    assert_eq!(n.saved_text(), "Correo\nTítulo 1\n\nContenido privado");
    assert_eq!(n.body, "Contenido privado");
}

#[test]
fn accent_search_keeps_private_content_hidden() {
    let now = Instant::now();
    let mut h = History::default();
    h.ingest(vec![], now, true);
    let mut entry = notice(1, "Música");
    entry.title = "Mensaje de García".into();
    h.ingest(vec![entry], now, true);
    assert_eq!(h.matching("musica", false).len(), 1);
    assert!(h.matching("garcia", false).is_empty());
    h.private = false;
    assert_eq!(h.matching("garcia musica", false).len(), 1);
}

#[test]
fn notification_badge_clicks_cover_the_whole_icon_at_every_scale() {
    use dynamicbar_native_preview::notifications::{badge_hit, badge_hit_bounds};
    for dpi in [96, 144, 192] {
        let scale = |v| v * dpi as i32 / 96;
        assert!(badge_hit(
            scale(280),
            scale(40),
            dpi,
            false,
            scale(229),
            scale(12)
        ));
        assert!(badge_hit(
            scale(280),
            scale(40),
            dpi,
            false,
            scale(252),
            scale(29)
        ));
        assert!(!badge_hit(
            scale(280),
            scale(40),
            dpi,
            false,
            scale(190),
            scale(20)
        ));
        assert!(badge_hit(
            scale(64),
            scale(112),
            dpi,
            true,
            scale(20),
            scale(78)
        ));
        assert!(badge_hit(
            scale(64),
            scale(112),
            dpi,
            true,
            scale(48),
            scale(88)
        ));
        assert!(!badge_hit(
            scale(64),
            scale(112),
            dpi,
            true,
            scale(32),
            scale(32)
        ));
        let area = badge_hit_bounds(scale(280), scale(40), dpi, false);
        assert!(!badge_hit(
            scale(280),
            scale(40),
            dpi,
            false,
            area.x + area.width,
            area.y
        ));
    }
    assert!(!badge_hit(0, 0, 96, false, 0, 0));
}

#[test]
fn notice_motion_expires_and_suppression_removes_its_start() {
    let now = Instant::now();
    let mut h = History::default();
    h.ingest(vec![], now, false);
    h.ingest(vec![notice(1, "Chat")], now, false);
    assert_eq!(h.preview_started(now), Some(now));
    assert_eq!(h.preview_started(now + Duration::from_secs(5)), None);
    h.dismiss_preview();
    assert_eq!(h.preview_started(now), None);
}

#[test]
fn each_new_notice_can_preview_while_music_is_open() {
    let now = Instant::now();
    let mut h = History::default();
    h.private = false;
    h.ingest(vec![], now, false);
    h.ingest(vec![notice(1, "Chat")], now, false);
    h.ingest(vec![notice(2, "Chat")], now + Duration::from_secs(6), false);
    assert_eq!(
        h.preview(now + Duration::from_secs(6)).unwrap().1,
        "Título 2"
    );
    h.ingest(
        vec![notice(3, "Chat")],
        now + Duration::from_secs(12),
        false,
    );
    assert_eq!(
        h.preview(now + Duration::from_secs(12)).unwrap().1,
        "Título 3"
    );
    assert_eq!(h.unread(), 3);
}
