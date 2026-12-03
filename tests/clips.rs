use dynamicbar_native_preview::clips::History;

#[test]
fn opt_in_pause_and_size_limits() {
    let mut h = History::default();
    assert!(!h.capture("secret"));
    h.enabled = true;
    assert!(!h.capture("  \n"));
    assert!(!h.capture(&"x".repeat(32769)));
    assert!(!h.capture(&"🎵".repeat(16385)));
    assert!(h.capture("hello\n世界"));
    h.enabled = false;
    assert!(!h.capture("paused"));
    assert_eq!(h.entries.len(), 1);
}

#[test]
fn duplicates_keep_pin_and_move_to_front() {
    let mut h = History::default();
    h.enabled = true;
    h.capture("first");
    let id = h.entries[0].id;
    h.pin(id);
    h.capture("second");
    h.capture("first");
    assert_eq!(h.entries.len(), 2);
    assert_eq!(h.entries[0].id, id);
    assert!(h.entries[0].pinned);
    assert_eq!(h.matching("FIRST")[0].id, id);
    assert!(h.matching("missing").is_empty());
    h.capture("Mañana revisar enlace https://example.test");
    assert_eq!(h.matching("MAÑANA enlace").len(), 1);
    assert_eq!(h.matching("")[0].id, id);
    h.capture("Música de García");
    assert_eq!(h.matching("musica garcia").len(), 1);
}

#[test]
fn type_filters_combine_with_search_and_preserve_history() {
    use dynamicbar_native_preview::clips::{Filter, Image, ImageFormat};
    use std::sync::Arc;
    let mut h = History::default();
    h.enabled = true;
    h.capture("Nota para mañana");
    let note = h.entries[0].id;
    h.pin(note);
    h.capture("https://example.test/mañana");
    h.capture("https://example.test/ con espacios");
    h.capture_image(Arc::new(
        Image::new(1, 1, vec![0, 0, 0, 255], ImageFormat::Dib, vec![1]).unwrap(),
    ));
    assert_eq!(h.filtered("", Filter::All).len(), 4);
    assert_eq!(h.filtered("", Filter::Text).len(), 2);
    assert_eq!(h.filtered("MAÑANA", Filter::Links).len(), 1);
    assert!(h.filtered("mañana", Filter::Images).is_empty());
    assert_eq!(h.filtered("1×1", Filter::Images).len(), 1);
    assert_eq!(h.filtered("", Filter::Pinned)[0].id, note);
    h.pin(note);
    assert!(h.filtered("", Filter::Pinned).is_empty());
    assert_eq!(h.entries.len(), 4);
    assert!(h.enabled);
}

#[test]
fn unicode_link_filter_does_not_apply_shelf_storage_limits() {
    use dynamicbar_native_preview::clips::Filter;
    let url = format!("HTTPS://example.test/{}", "界".repeat(22000));
    let mut h = History::default();
    h.enabled = true;
    assert!(h.capture(&url));
    assert!(dynamicbar_native_preview::shelf::Item::text(&url).is_err());
    assert_eq!(h.filtered("", Filter::Links).len(), 1);
    assert!(h.filtered("", Filter::Text).is_empty());
}

#[test]
fn bounded_history_preserves_pins_and_clear_is_explicit() {
    let mut h = History::default();
    h.enabled = true;
    h.capture("keep");
    let id = h.entries[0].id;
    h.pin(id);
    for i in 0..100 {
        h.capture(&format!("entry {i}"));
    }
    assert_eq!(h.entries.len(), 50);
    assert!(h.entries.iter().any(|e| e.id == id));
    h.clear_recent();
    assert_eq!(h.entries.len(), 1);
    h.remove(id);
    assert!(h.entries.is_empty());
    for i in 0..50 {
        h.capture(&format!("pinned {i}"));
        h.pin(h.entries[0].id);
    }
    assert!(!h.capture("full"));
    h.clear_all();
    assert!(h.entries.is_empty());
}

#[test]
fn undo_restores_removed_identity_position_and_pin_until_the_next_capture() {
    let mut h = History::default();
    h.enabled = true;
    h.capture("primera");
    let first = h.entries[0].id;
    h.pin(first);
    h.capture("segunda");
    let second = h.entries[0].id;
    h.remove(first);
    assert!(h.can_undo_remove());
    h.remove(u64::MAX);
    assert!(h.can_undo_remove());
    assert_eq!(h.undo_remove(), Some(first));
    assert_eq!(h.entries[1].id, first);
    assert!(h.entries[1].pinned);
    assert!(!h.can_undo_remove());
    h.remove(first);
    h.remove(second);
    assert_eq!(h.undo_remove(), Some(second));
    assert!(h.undo_remove().is_none());
    h.remove(second);
    assert!(!h.capture("   "));
    assert!(h.can_undo_remove());
    h.enabled = false;
    assert!(!h.capture("pausada"));
    assert!(h.can_undo_remove());
    h.enabled = true;
    assert!(h.capture("nueva"));
    assert!(!h.can_undo_remove());
    let current = h.entries[0].id;
    h.remove(current);
    h.capture("otra");
    let other = h.entries[0].id;
    h.remove(other);
    h.clear_recent();
    assert!(h.undo_remove().is_none());
    assert_eq!(h.memory_bytes(), 0);
    h.capture("borrar todo");
    h.remove(h.entries[0].id);
    h.clear_all();
    assert!(h.undo_remove().is_none());
    assert_eq!(h.memory_bytes(), 0);
    h.capture("quedará");
    let retained = h.entries[0].id;
    h.capture("retirada");
    h.remove(h.entries[0].id);
    assert!(h.can_undo_remove());
    h.capture("quedará");
    assert_eq!(h.entries[0].id, retained);
    assert!(!h.can_undo_remove());
}

#[test]
fn image_undo_is_counted_in_the_budget_and_a_new_capture_releases_it_first() {
    use dynamicbar_native_preview::clips::{Image, ImageFormat, MAX_HISTORY_BYTES};
    use std::sync::Arc;
    let image = |color| {
        Arc::new(
            Image::new(
                2048,
                3072,
                vec![color; 24 * 1024 * 1024],
                ImageFormat::Dib,
                vec![color],
            )
            .unwrap(),
        )
    };
    let mut h = History::default();
    h.enabled = true;
    let picture = image(1);
    let weak = Arc::downgrade(&picture);
    h.capture_image(picture);
    let removed = h.entries[0].id;
    h.capture_image(image(2));
    let before = h.memory_bytes();
    h.remove(removed);
    assert_eq!(h.memory_bytes(), before);
    assert!(weak.upgrade().is_some());
    assert_eq!(h.undo_remove(), Some(removed));
    h.remove(removed);
    let kept = h.entries[0].id;
    h.pin(kept);
    let excessive = Arc::new(
        Image::new(
            2048,
            4096,
            vec![9; 32 * 1024 * 1024],
            ImageFormat::Dib,
            vec![9; 16 * 1024 * 1024],
        )
        .unwrap(),
    );
    assert!(!h.capture_image(excessive));
    assert!(h.can_undo_remove());
    assert_eq!(h.memory_bytes(), before);
    assert_eq!(h.entries[0].id, kept);
    assert!(weak.upgrade().is_some());
    assert!(h.capture_image(image(3)));
    assert!(weak.upgrade().is_none());
    assert!(!h.can_undo_remove());
    assert_eq!(h.entries.len(), 2);
    assert!(h.memory_bytes() <= MAX_HISTORY_BYTES);
}

#[test]
fn cleaning_a_snapshot_preserves_pins_hidden_entries_and_later_captures() {
    let mut h = History::default();
    h.enabled = true;
    h.capture("oculta");
    let hidden = h.entries[0].id;
    h.capture("visible una");
    let removed = h.entries[0].id;
    h.capture("visible fijada");
    let pinned = h.entries[0].id;
    h.pin(pinned);
    let snapshot: Vec<_> = h
        .matching("visible")
        .iter()
        .map(|e| (e.id, e.revision))
        .collect();
    h.capture("visible nueva");
    let fresh = h.entries[0].id;
    assert_eq!(h.clear_unpinned(&snapshot), 1);
    assert!(!h.entries.iter().any(|e| e.id == removed));
    for id in [hidden, pinned, fresh] {
        assert!(h.entries.iter().any(|e| e.id == id));
    }
    h.remove(hidden);
    assert!(h.can_undo_remove());
    h.clear_unpinned(&[]);
    assert!(h.can_undo_remove());
    let snapshot: Vec<_> = h
        .entries
        .iter()
        .filter(|entry| [pinned, fresh].contains(&entry.id))
        .map(|entry| (entry.id, entry.revision))
        .collect();
    assert_eq!(h.clear_unpinned(&snapshot), 1);
    assert!(!h.can_undo_remove());
}

#[test]
fn cleaning_a_snapshot_preserves_a_duplicate_recaptured_after_it_was_opened() {
    let mut h = History::default();
    h.enabled = true;
    h.capture("repetida");
    let id = h.entries[0].id;
    let snapshot = vec![(id, h.entries[0].revision)];
    h.capture("otra");
    h.capture("repetida");
    assert_eq!(h.entries[0].id, id);
    assert_eq!(h.clear_unpinned(&snapshot), 0);
    assert_eq!(h.entries.len(), 2);
}

#[test]
fn image_limits_dedup_and_shared_pixels() {
    use dynamicbar_native_preview::clips::{Image, ImageFormat};
    use std::sync::Arc;
    assert!(Image::new(0, 1, vec![], ImageFormat::Dib, vec![]).is_none());
    assert!(Image::new(4096, 4096, vec![], ImageFormat::Dib, vec![]).is_none());
    let image = Arc::new(
        Image::new(
            2,
            1,
            vec![0, 0, 255, 255, 0, 255, 0, 255],
            ImageFormat::Dib,
            vec![1, 2],
        )
        .unwrap(),
    );
    let mut h = History::default();
    assert!(!h.capture_image(image.clone()));
    h.enabled = true;
    assert!(h.capture_image(image.clone()));
    let id = h.entries[0].id;
    h.pin(id);
    h.capture("separate text");
    h.capture_image(image.clone());
    assert_eq!(h.entries.len(), 2);
    assert_eq!(h.entries[0].id, id);
    assert!(h.entries[0].pinned);
    assert!(Arc::ptr_eq(h.entries[0].image.as_ref().unwrap(), &image));
    assert_eq!(h.matching("imagen 2×1").len(), 1);
    h.clear_recent();
    assert_eq!(h.entries.len(), 1);
    h.remove(id);
    assert!(h.entries.is_empty());
}

#[test]
fn image_budget_rejects_without_evicting_pins_or_other_entries() {
    use dynamicbar_native_preview::clips::{Image, ImageFormat};
    use std::sync::Arc;
    let image = |color: u8| {
        Arc::new(
            Image::new(
                2048,
                4096,
                vec![color; 32 * 1024 * 1024],
                ImageFormat::Dib,
                vec![color],
            )
            .unwrap(),
        )
    };
    let mut h = History::default();
    h.enabled = true;
    h.capture_image(image(1));
    h.pin(h.entries[0].id);
    h.capture("must survive rejection");
    assert!(!h.capture_image(image(2)));
    assert_eq!(h.entries.len(), 2);
    assert_eq!(h.entries[0].text, "must survive rejection");
    h.pin(h.entries[1].id);
    assert!(h.capture_image(image(2)));
    assert_eq!(h.entries.len(), 2);
    assert!(h.entries.iter().any(|e| e.text == "must survive rejection"));
}

#[test]
fn dib_layout_bounds_and_orientation() {
    use dynamicbar_native_preview::clips::dib_layout;
    let mut dib = vec![0u8; 48];
    dib[0..4].copy_from_slice(&40u32.to_le_bytes());
    dib[4..8].copy_from_slice(&2i32.to_le_bytes());
    dib[8..12].copy_from_slice(&(-1i32).to_le_bytes());
    dib[12..14].copy_from_slice(&1u16.to_le_bytes());
    dib[14..16].copy_from_slice(&32u16.to_le_bytes());
    let layout = dib_layout(&dib).unwrap();
    assert_eq!((layout.width, layout.height, layout.offset), (2, 1, 40));
    assert!(dib_layout(&dib[..47]).is_none());
    dib[4..8].copy_from_slice(&i32::MAX.to_le_bytes());
    assert!(dib_layout(&dib).is_none());
    dib[4..8].copy_from_slice(&2i32.to_le_bytes());
    dib[8..12].copy_from_slice(&i32::MIN.to_le_bytes());
    assert!(dib_layout(&dib).is_none());
}

#[cfg(windows)]
#[allow(dead_code)]
#[path = "../src/clipboard_image.rs"]
mod clipboard_image;

#[cfg(windows)]
#[test]
fn wic_roundtrip_dib_png_and_explicit_file_never_overwrite() {
    use dynamicbar_native_preview::clips::ImageFormat;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
    }
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe {
                CoUninitialize();
            }
        }
    }
    let _com = Com;
    // A bottom-up 24-bit DIB with red then green pixels and two bytes of row padding.
    let mut dib = vec![0u8; 48];
    dib[..4].copy_from_slice(&40u32.to_le_bytes());
    dib[4..8].copy_from_slice(&2i32.to_le_bytes());
    dib[8..12].copy_from_slice(&1i32.to_le_bytes());
    dib[12..14].copy_from_slice(&1u16.to_le_bytes());
    dib[14..16].copy_from_slice(&24u16.to_le_bytes());
    dib[40..48].copy_from_slice(&[0, 0, 255, 0, 255, 0, 0, 0]);
    let image = clipboard_image::decode(dib.clone(), ImageFormat::Dib).unwrap();
    assert_eq!(image.original, dib);
    assert_eq!(image.pixels, [0, 0, 255, 255, 0, 255, 0, 255]);
    // V5 top-down bitfields preserve alpha and use the same original byte payload.
    let mut v5 = vec![0u8; 128];
    v5[..4].copy_from_slice(&124u32.to_le_bytes());
    v5[4..8].copy_from_slice(&1i32.to_le_bytes());
    v5[8..12].copy_from_slice(&(-1i32).to_le_bytes());
    v5[12..14].copy_from_slice(&1u16.to_le_bytes());
    v5[14..16].copy_from_slice(&32u16.to_le_bytes());
    v5[16..20].copy_from_slice(&3u32.to_le_bytes());
    for (offset, mask) in [
        (40, 0x00ff0000u32),
        (44, 0x0000ff00),
        (48, 0x000000ff),
        (52, 0xff000000),
    ] {
        v5[offset..offset + 4].copy_from_slice(&mask.to_le_bytes());
    }
    v5[56..60].copy_from_slice(&0x73524742u32.to_le_bytes());
    v5[124..128].copy_from_slice(&[30, 60, 90, 128]);
    let alpha_image = clipboard_image::decode(v5.clone(), ImageFormat::DibV5).unwrap();
    assert_eq!(alpha_image.original, v5);
    assert_eq!(alpha_image.pixels, [30, 60, 90, 128]);
    let alpha_png = clipboard_image::encode_png(&alpha_image).unwrap();
    let compatibility = clipboard_image::dibv5(&alpha_image).unwrap();
    assert_eq!(
        u32::from_le_bytes(compatibility[..4].try_into().unwrap()),
        124
    );
    assert_eq!(
        clipboard_image::decode(compatibility, ImageFormat::DibV5)
            .unwrap()
            .pixels,
        alpha_image.pixels
    );
    assert_eq!(
        clipboard_image::decode(alpha_png, ImageFormat::Png)
            .unwrap()
            .pixels,
        [30, 60, 90, 128]
    );
    let png = clipboard_image::encode_png(&image).unwrap();
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    let decoded = clipboard_image::decode(png.clone(), ImageFormat::Png).unwrap();
    assert_eq!(decoded.pixels, image.pixels);
    assert_eq!(decoded.original, png);
    let mut too_large = png;
    too_large[16..20].copy_from_slice(&10000000u32.to_be_bytes());
    assert!(clipboard_image::decode(too_large, ImageFormat::Png).is_err());
    assert!(clipboard_image::decode(vec![0; 50], ImageFormat::Png).is_err());
    let directory = std::env::temp_dir().join(format!(
        "dynamicbar-image-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&directory).unwrap();
    let path = directory.join("explicit.png");
    clipboard_image::save_new(&path, &alpha_image).unwrap();
    let saved = std::fs::read(&path).unwrap();
    assert_eq!(
        clipboard_image::decode(saved.clone(), ImageFormat::Png)
            .unwrap()
            .pixels,
        alpha_image.pixels
    );
    assert_eq!(
        clipboard_image::save_new(&path, &image).unwrap_err().kind(),
        std::io::ErrorKind::AlreadyExists
    );
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_dir(&directory).unwrap();
}
