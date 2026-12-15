use dynamicbar_native_preview::{
    preferences::{CompactSize, Preferences, fullscreen_covers},
    state::Bounds,
};
use std::{fs, path::PathBuf};

fn fixture() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "dynamicbar-preferences-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ))
}

#[test]
fn lyrics_network_choice_round_trips_and_migrates_without_changing_appearance() {
    let root = fixture();
    let mut value = Preferences {
        lyrics_enabled: false,
        ..Preferences::default()
    };
    value.save(&root).unwrap();
    assert!(!Preferences::load(&root).unwrap().lyrics_enabled);
    value.lyrics_enabled = true;
    value.save(&root).unwrap();
    assert!(Preferences::load(&root).unwrap().lyrics_enabled);
    fs::write(root.join("preferences.db"), b"DBPREFS2\x03\x0d").unwrap();
    let migrated = Preferences::load(&root).unwrap();
    assert!(migrated.lyrics_enabled);
    assert!(!migrated.glow_visible);
    assert!(migrated.reduce_motion);
    migrated.save(&root).unwrap();
    assert_eq!(Preferences::load(&root).unwrap(), migrated);
    assert!(
        fs::read_dir(root.join("preferences-backups"))
            .unwrap()
            .any(|e| fs::read(e.unwrap().path()).unwrap() == b"DBPREFS2\x03\x0d")
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn preferences_round_trip_all_combinations_and_keep_profiles_separate() {
    let root = fixture();
    let live = root.join("profile");
    let demo = root.join("demo");
    assert_eq!(Preferences::load(&live).unwrap(), Preferences::default());
    assert!(!live.exists());
    for size in [CompactSize::Small, CompactSize::Medium, CompactSize::Large] {
        for flags in 0..32 {
            let value = Preferences {
                volume_wheel: flags & 1 != 0,
                glow_motion: flags & 2 != 0,
                hide_fullscreen: flags & 4 != 0,
                concentration: flags & 8 != 0,
                compact_size: size,
                hover_preview: flags & 16 == 0,
                ..Preferences::default()
            };
            value.save(&live).unwrap();
            assert_eq!(Preferences::load(&live).unwrap(), value);
            assert_eq!(Preferences::load(&demo).unwrap(), Preferences::default());
        }
    }
    assert_eq!(root.parent().unwrap(), std::env::temp_dir());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn bad_preferences_are_reported_without_overwriting_the_file() {
    let root = fixture();
    fs::create_dir_all(&root).unwrap();
    for data in [
        b"broken".as_slice(),
        b"DBPREFS1\x80",
        b"DBPREFS1\x30",
        b"DBPREFS1\x01trailing",
    ] {
        fs::write(root.join("preferences.db"), data).unwrap();
        assert!(Preferences::load(&root).is_err());
        assert_eq!(fs::read(root.join("preferences.db")).unwrap(), data);
    }
    assert_eq!(root.parent().unwrap(), std::env::temp_dir());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn existing_preferences_keep_medium_size_without_enabling_concentration() {
    let root = fixture();
    fs::create_dir_all(&root).unwrap();
    for flags in 0..8 {
        let mut bytes = b"DBPREFS1".to_vec();
        bytes.push(flags);
        fs::write(root.join("preferences.db"), bytes).unwrap();
        let preferences = Preferences::load(&root).unwrap();
        assert_eq!(preferences.compact_size, CompactSize::Medium);
        assert!(!preferences.concentration);
        assert!(preferences.hover_preview);
        assert_eq!(preferences.hide_fullscreen, flags & 4 != 0);
        assert_eq!(preferences.volume_wheel, flags & 1 != 0);
        assert_eq!(preferences.glow_motion, flags & 2 != 0);
    }
    assert_eq!(root.parent().unwrap(), std::env::temp_dir());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn concentration_blocks_only_automatic_preview_and_notice() {
    let normal = Preferences::default();
    assert!(normal.allow_preview(false, false));
    assert!(!normal.allow_preview(true, false));
    assert!(!normal.allow_preview(false, true));
    assert!(normal.allow_notice(false));
    assert!(!normal.allow_notice(true));
    let quiet = Preferences {
        concentration: true,
        ..normal
    };
    assert!(!quiet.allow_preview(false, false));
    assert!(!quiet.allow_notice(false));
    assert!(!quiet.allow_notice(true));
}

#[test]
fn disabling_hover_keeps_notices_and_other_settings_independent() {
    let value = Preferences {
        hover_preview: false,
        ..Preferences::default()
    };
    assert!(!value.allow_preview(false, false));
    assert!(value.allow_notice(false));
    let quiet = Preferences {
        concentration: true,
        ..value
    };
    assert!(!quiet.allow_notice(false));
    assert!(
        !Preferences {
            concentration: false,
            ..quiet
        }
        .allow_preview(false, false)
    );
}

#[test]
fn fullscreen_requires_covering_the_same_display_and_valid_dimensions() {
    let monitor = Bounds {
        x: -1920,
        y: 0,
        width: 1920,
        height: 1080,
    };
    assert!(fullscreen_covers(monitor, monitor));
    assert!(!fullscreen_covers(
        Bounds {
            height: 1040,
            ..monitor
        },
        monitor
    ));
    assert!(!fullscreen_covers(Bounds { x: 0, ..monitor }, monitor));
    assert!(!fullscreen_covers(
        Bounds {
            width: 0,
            ..monitor
        },
        monitor
    ));
    assert!(!fullscreen_covers(
        monitor,
        Bounds {
            height: 0,
            ..monitor
        }
    ));
}

#[test]
fn failed_save_does_not_change_the_existing_preferences() {
    let root = fixture();
    let original = Preferences::default();
    original.save(&root).unwrap();
    let changed = Preferences {
        hide_fullscreen: true,
        ..original
    };
    assert!(changed.save(&root.join("preferences.db")).is_err());
    assert_eq!(Preferences::load(&root).unwrap(), original);
    assert_eq!(root.parent().unwrap(), std::env::temp_dir());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn appearance_choices_round_trip_and_legacy_profiles_keep_the_existing_look() {
    use dynamicbar_native_preview::preferences::Accent;
    let root = fixture();
    for accent in [
        Accent::Automatic,
        Accent::Ocean,
        Accent::Sand,
        Accent::Neutral,
    ] {
        for visible in [false, true] {
            for reduce in [false, true] {
                let value = Preferences {
                    accent,
                    glow_visible: visible,
                    reduce_motion: reduce,
                    concentration: true,
                    compact_size: CompactSize::Large,
                    ..Preferences::default()
                };
                value.save(&root).unwrap();
                assert_eq!(Preferences::load(&root).unwrap(), value);
            }
        }
    }
    fs::write(root.join("preferences.db"), b"DBPREFS1\x03").unwrap();
    let legacy = Preferences::load(&root).unwrap();
    assert_eq!(legacy.accent, Accent::Automatic);
    assert!(legacy.glow_visible);
    assert!(!legacy.reduce_motion);
    for bytes in [
        b"DBPREFS2\x03\x80".as_slice(),
        b"DBPREFS2\x03",
        b"DBPREFS2\x03\x00extra",
    ] {
        fs::write(root.join("preferences.db"), bytes).unwrap();
        assert!(Preferences::load(&root).is_err());
        assert_eq!(fs::read(root.join("preferences.db")).unwrap(), bytes);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn appearance_policy_respects_system_motion_and_keeps_a_fixed_accent_stable() {
    use dynamicbar_native_preview::preferences::Accent;
    let normal = Preferences::default();
    assert!(normal.animate_glow(false, true, false));
    assert!(!normal.animate_glow(true, true, false));
    assert!(!normal.animate_glow(false, false, false));
    assert!(!normal.animate_glow(false, true, true));
    assert!(normal.effective_reduce_motion(true));
    assert!(!normal.effective_reduce_motion(false));
    for value in [
        Preferences {
            glow_visible: false,
            ..normal
        },
        Preferences {
            reduce_motion: true,
            ..normal
        },
        Preferences {
            concentration: true,
            ..normal
        },
    ] {
        assert!(!value.animate_glow(false, true, false));
    }
    assert!(
        Preferences {
            reduce_motion: true,
            ..normal
        }
        .effective_reduce_motion(false)
    );
    for accent in [Accent::Ocean, Accent::Sand, Accent::Neutral] {
        assert_eq!(accent.resolve(0xff0000), accent.resolve(0x0000ff));
    }
    assert_eq!(Accent::Automatic.resolve(0x123456), 0x123456);
}

#[test]
fn saving_legacy_preferences_preserves_the_original_before_migration() {
    let root = fixture();
    fs::create_dir_all(&root).unwrap();
    let legacy = b"DBPREFS1\x43";
    fs::write(root.join("preferences.db"), legacy).unwrap();
    let mut settings = Preferences::load(&root).unwrap();
    assert!(!root.join("preferences-backups").exists());
    settings.reduce_motion = true;
    settings.save(&root).unwrap();
    assert_eq!(Preferences::load(&root).unwrap(), settings);
    let backups: Vec<_> = fs::read_dir(root.join("preferences-backups"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read(&backups[0]).unwrap(), legacy);
    settings.save(&root).unwrap();
    assert_eq!(
        fs::read_dir(root.join("preferences-backups"))
            .unwrap()
            .count(),
        1
    );
    assert_eq!(fs::read(&backups[0]).unwrap(), legacy);
    assert!(root.starts_with(std::env::temp_dir()));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_legacy_backup_keeps_the_old_settings_and_current_saves_need_no_backup() {
    let root = fixture();
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("preferences-backups"), b"blocked").unwrap();
    let legacy = b"DBPREFS1\x03";
    fs::write(root.join("preferences.db"), legacy).unwrap();
    assert!(Preferences::default().save(&root).is_err());
    assert_eq!(fs::read(root.join("preferences.db")).unwrap(), legacy);
    fs::write(root.join("preferences.db"), b"DBPREFS3\x03\x00\x01").unwrap();
    assert!(Preferences::default().save(&root).is_err());
    fs::write(root.join("preferences.db"), b"DBPREFS4\x03\x00\x01\x02").unwrap();
    Preferences::default().save(&root).unwrap();
    assert_eq!(
        fs::read(root.join("preferences-backups")).unwrap(),
        b"blocked"
    );
    assert!(root.starts_with(std::env::temp_dir()));
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn automatic_capture_defaults_on_and_opt_out_survives_restart() {
    let root = fixture();
    let mut value = Preferences::default();
    assert!(value.clipboard_enabled && value.notifications_enabled);
    value.clipboard_enabled = false;
    value.notifications_enabled = false;
    value.save(&root).unwrap();
    let loaded = Preferences::load(&root).unwrap();
    assert!(!loaded.clipboard_enabled && !loaded.notifications_enabled);
    assert_eq!(
        root.canonicalize().unwrap().parent().unwrap(),
        std::env::temp_dir().canonicalize().unwrap()
    );
    std::fs::remove_dir_all(root).unwrap();
}
#[test]
fn corner_rounding_survives_saving_with_capture_opt_out() {
    let root = fixture();
    for level in 0..=3 {
        let value = Preferences {
            corner_rounding: level,
            clipboard_enabled: false,
            ..Default::default()
        };
        value.save(&root).unwrap();
        assert_eq!(Preferences::load(&root).unwrap(), value);
    }
    assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn auto_hide_is_opt_in_and_survives_saving_other_choices() {
    let root = fixture();
    assert!(!Preferences::default().auto_hide);
    let value = Preferences {
        auto_hide: true,
        corner_rounding: 3,
        ..Preferences::default()
    };
    value.save(&root).unwrap();
    assert_eq!(Preferences::load(&root).unwrap(), value);
    let next = Preferences {
        lyrics_enabled: false,
        ..value
    };
    next.save(&root).unwrap();
    assert_eq!(Preferences::load(&root).unwrap(), next);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn notice_privacy_defaults_to_visible_and_is_saved_independently() {
    let root = fixture();
    assert!(!Preferences::default().notifications_private);
    let private = Preferences {
        notifications_private: true,
        auto_hide: true,
        ..Preferences::default()
    };
    private.save(&root).unwrap();
    assert_eq!(Preferences::load(&root).unwrap(), private);
    let visible = Preferences {
        notifications_private: false,
        lyrics_enabled: false,
        ..private
    };
    visible.save(&root).unwrap();
    assert_eq!(Preferences::load(&root).unwrap(), visible);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn color_coverage_round_trips_without_changing_privacy_and_loads_old_profiles() {
    let root = fixture();
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("preferences.db"), b"DBPREFS3\x03\x00\x01").unwrap();
    assert_eq!(Preferences::load(&root).unwrap().color_spread, 0);
    for spread in 0..=3 {
        let value = Preferences {
            color_spread: spread,
            notifications_private: true,
            notifications_enabled: false,
            clipboard_enabled: false,
            ..Default::default()
        };
        value.save(&root).unwrap();
        assert_eq!(Preferences::load(&root).unwrap(), value);
    }
    let original = b"DBPREFS3\x03\x00\x41";
    fs::write(root.join("preferences.db"), original).unwrap();
    assert!(Preferences::load(&root).is_err());
    assert_eq!(fs::read(root.join("preferences.db")).unwrap(), original);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stepped_sizes_round_trip_without_changing_other_preferences() {
    let root = fixture();
    for step in 0..=8 {
        let size = CompactSize::from_step(step);
        assert_eq!(size.step(), step);
        let value = Preferences {
            compact_size: size,
            color_spread: 3,
            notifications_private: true,
            ..Preferences::default()
        };
        value.save(&root).unwrap();
        assert_eq!(Preferences::load(&root).unwrap(), value);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn stepped_format_rejects_unknown_sizes_and_preserves_v3_on_migration() {
    let root = fixture();
    fs::create_dir_all(&root).unwrap();
    for step in [9, 255] {
        let mut bytes = b"DBPREFS4\x03\x00\x01\x00".to_vec();
        bytes[11] = step;
        fs::write(root.join("preferences.db"), &bytes).unwrap();
        assert!(Preferences::load(&root).is_err());
        assert_eq!(fs::read(root.join("preferences.db")).unwrap(), bytes);
    }
    for (code, size) in [
        (0, CompactSize::Medium),
        (1, CompactSize::Small),
        (2, CompactSize::Large),
    ] {
        let mut bytes = b"DBPREFS3\x03\x70\x3f".to_vec();
        bytes[8] |= code << 4;
        fs::write(root.join("preferences.db"), &bytes).unwrap();
        let settings = Preferences::load(&root).unwrap();
        assert_eq!(settings.compact_size, size);
        settings.save(&root).unwrap();
        assert_eq!(Preferences::load(&root).unwrap(), settings);
        assert!(
            fs::read_dir(root.join("preferences-backups"))
                .unwrap()
                .any(|entry| fs::read(entry.unwrap().path()).unwrap() == bytes)
        );
    }
    fs::remove_dir_all(root).unwrap();
}
