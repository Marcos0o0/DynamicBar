use dynamicbar_native_preview::mixer::{Session, Target, groups, valid_target};

fn session(id: &str, app: &str, volume: u8, muted: bool) -> Session {
    Session {
        id: id.into(),
        app: app.into(),
        name: app.into(),
        path: None,
        source_id: None,
        volume,
        muted,
    }
}

#[test]
fn several_sessions_form_one_app_without_losing_their_exact_targets() {
    let rows = groups(&[
        session("a", "browser", 30, false),
        session("b", "browser", 80, true),
        session("c", "music", 50, false),
    ]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].ids, ["a", "b"]);
    assert_eq!(rows[0].volume, 80);
    assert!(!rows[0].muted);
    assert!(rows[0].mixed);
}

#[test]
fn muting_does_not_destroy_the_level_and_all_muted_sessions_stay_muted() {
    let rows = groups(&[
        session("a", "music", 64, true),
        session("b", "music", 64, true),
    ]);
    assert_eq!(rows[0].volume, 64);
    assert!(rows[0].muted);
    assert!(!rows[0].mixed);
}

#[test]
fn commands_cannot_cross_a_device_change_or_target_a_replacement_session() {
    let selected = Target {
        generation: 3,
        ids: vec!["old".into()],
    };
    assert!(valid_target(&selected, 3, &["old".into(), "new".into()]));
    assert!(!valid_target(&selected, 4, &["old".into()]));
    assert!(!valid_target(&selected, 3, &["replacement".into()]));
    assert!(!valid_target(
        &Target {
            generation: 3,
            ids: vec!["old".into(), "gone".into()]
        },
        3,
        &["old".into()]
    ));
}

#[test]
fn master_volume_is_tied_to_its_original_device_too() {
    let target = Target {
        generation: 7,
        ids: vec![],
    };
    assert!(valid_target(&target, 7, &[]));
    assert!(!valid_target(&target, 8, &[]));
}

#[test]
fn order_and_targets_are_deterministic_and_duplicate_ids_are_not_written_twice() {
    let rows = groups(&[
        session("z", "Zulu", 40, false),
        session("b", "Alpha", 20, false),
        session("a", "Alpha", 20, false),
        session("a", "Alpha", 20, false),
    ]);
    assert_eq!(rows[0].name, "Alpha");
    assert_eq!(rows[0].ids, ["a", "b"]);
    assert_eq!(rows[1].name, "Zulu");
}

#[test]
fn music_volume_resolves_only_the_selected_application() {
    use dynamicbar_native_preview::mixer::music_group;
    let mut spotify = session("spotify", "spotify-app", 35, false);
    spotify.path = Some(r"C:\Apps\Spotify.exe".into());
    let mut browser = session("browser", "edge-app", 80, false);
    browser.path = Some(r"C:\Apps\msedge.exe".into());
    let mut apple = session("apple", "apple-app", 60, true);
    apple.source_id = Some("AppleInc.AppleMusicWin_test!App".into());
    let sessions = vec![spotify.clone(), browser, apple];
    assert_eq!(music_group("Spotify.exe", &sessions).unwrap().volume, 35);
    assert_eq!(
        music_group("SPOTIFY.EXE", &sessions).unwrap().ids,
        ["spotify"]
    );
    assert_eq!(
        music_group("msedge.exe", &sessions).unwrap().ids,
        vec!["browser"]
    );
    assert_eq!(
        music_group("AppleInc.AppleMusicWin_test!App", &sessions)
            .unwrap()
            .ids,
        vec!["apple"]
    );
    assert!(music_group("unknown", &sessions).is_none());
    assert!(music_group("", &sessions).is_none());
    let mut duplicate = spotify.clone();
    duplicate.app = "another-install".into();
    assert!(music_group("Spotify.exe", &[spotify, duplicate]).is_none());
}
