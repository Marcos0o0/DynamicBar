use dynamicbar_native_preview::shelf::{Item, Kind, Section, Shelf};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static SERIAL: AtomicU64 = AtomicU64::new(0);

#[test]
fn loading_preserves_declared_text_and_rejects_trimmed_content_without_rewriting_data() {
    let dir = Directory::new();
    let encode = |kind: u8, value: &str| {
        let mut bytes = b"DBSHELF1".to_vec();
        bytes.push(0);
        bytes.extend(2u64.to_le_bytes());
        bytes.extend(1u32.to_le_bytes());
        bytes.extend(1u64.to_le_bytes());
        bytes.push(kind);
        bytes.extend((value.len() as u32).to_le_bytes());
        bytes.extend(value.as_bytes());
        bytes
    };
    for (kind, value) in [
        (1, "plain text"),
        (0, "  texto  "),
        (1, "https://example.test\n"),
    ] {
        let bytes = encode(kind, value);
        fs::write(dir.0.join("shelf.db"), &bytes).unwrap();
        assert!(Shelf::open(&dir.0).is_err(), "accepted {kind}: {value:?}");
        assert_eq!(fs::read(dir.0.join("shelf.db")).unwrap(), bytes);
    }
    for (kind, value) in [
        (0, "texto 🎵\nsegunda línea"),
        (0, "https://example.test"),
        (1, "https://example.test"),
    ] {
        fs::write(dir.0.join("shelf.db"), encode(kind, value)).unwrap();
        let shelf = Shelf::open(&dir.0).unwrap();
        assert_eq!(shelf.items()[0].value, value);
        assert_eq!(
            shelf.items()[0].kind,
            if kind == 0 { Kind::Text } else { Kind::Link }
        );
    }
}

#[test]
fn multiple_file_references_commit_together_and_never_modify_originals() {
    let dir = Directory::new();
    let first = dir.0.join("á uno.txt");
    let second = dir.0.join("dos 🎵.txt");
    fs::write(&first, b"original uno").unwrap();
    fs::write(&second, b"original dos").unwrap();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    let items = vec![
        Item::file(first.clone()).unwrap(),
        Item::file(second.clone()).unwrap(),
    ];
    fs::create_dir(dir.0.join("shelf.next")).unwrap();
    assert!(shelf.add(items.clone()).is_err());
    assert!(shelf.items().is_empty());
    fs::remove_dir(dir.0.join("shelf.next")).unwrap();
    shelf.add(items).unwrap();
    assert_eq!(shelf.items().len(), 2);
    assert_eq!(fs::read(&first).unwrap(), b"original uno");
    assert_eq!(fs::read(&second).unwrap(), b"original dos");
    drop(shelf);
    let shelf = Shelf::open(&dir.0).unwrap();
    assert_eq!(shelf.items()[0].path(), Some(first));
    assert_eq!(shelf.items()[1].path(), Some(second));
}

#[test]
fn batch_reminders_keep_content_and_future_dates_across_restart() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf
        .add(vec![
            Item::text("A").unwrap(),
            Item::text("B").unwrap(),
            Item::text("Futuro").unwrap(),
        ])
        .unwrap();
    let ids: Vec<_> = shelf.items().iter().map(|i| i.id).collect();
    for (id, due) in ids.iter().zip([10, 20, 2000]) {
        shelf.remind(*id, Some(due)).unwrap();
    }
    let content = fs::read(dir.0.join("shelf.db")).unwrap();
    let pending = [(ids[0], 10), (ids[1], 20)];
    assert_eq!(shelf.remind_batch(&pending, Some(700)).unwrap(), 2);
    assert_eq!(shelf.items()[2].reminder, Some(2000));
    assert_eq!(
        shelf
            .remind_batch(&[(ids[0], 700), (ids[1], 700)], None)
            .unwrap(),
        2
    );
    assert_eq!(fs::read(dir.0.join("shelf.db")).unwrap(), content);
    drop(shelf);
    let shelf = Shelf::open(&dir.0).unwrap();
    assert_eq!(shelf.items().len(), 3);
    assert_eq!(shelf.items()[0].reminder, None);
    assert_eq!(shelf.items()[1].reminder, None);
    assert_eq!(shelf.items()[2].reminder, Some(2000));
}

#[test]
fn batch_reminders_reject_stale_duplicates_and_write_failure_without_partial_changes() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf
        .add(vec![Item::text("A").unwrap(), Item::text("B").unwrap()])
        .unwrap();
    let a = shelf.items()[0].id;
    let b = shelf.items()[1].id;
    shelf.remind(a, Some(10)).unwrap();
    shelf.remind(b, Some(20)).unwrap();
    let before = shelf.items().to_vec();
    let dates = fs::read(dir.0.join("reminders.db")).unwrap();
    for (snapshot, target) in [
        (vec![(a, 10), (b, 21)], None),
        (vec![(a, 10), (9999, 20)], None),
        (vec![(a, 10), (a, 10)], None),
        (vec![(a, 10)], Some(0)),
        (vec![(a, 10)], Some(253_402_300_800)),
    ] {
        assert!(shelf.remind_batch(&snapshot, target).is_err());
        assert_eq!(shelf.items(), before);
        assert_eq!(fs::read(dir.0.join("reminders.db")).unwrap(), dates);
    }
    fs::create_dir(dir.0.join("reminders.next")).unwrap();
    assert!(shelf.remind_batch(&[(a, 10), (b, 20)], None).is_err());
    assert_eq!(shelf.items(), before);
    assert_eq!(fs::read(dir.0.join("reminders.db")).unwrap(), dates);
    assert_eq!(shelf.remind_batch(&[], None).unwrap(), 0);
}

#[test]
fn reminder_survives_restart_and_done_keeps_its_content() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf
        .add(vec![Item::text("Revisar informe").unwrap()])
        .unwrap();
    let id = shelf.items()[0].id;
    let original_format = fs::read(dir.0.join("shelf.db")).unwrap();
    shelf.remind(id, Some(2_000_000_000)).unwrap();
    assert_eq!(fs::read(dir.0.join("shelf.db")).unwrap(), original_format);
    drop(shelf);
    let mut shelf = Shelf::open(&dir.0).unwrap();
    assert_eq!(shelf.items()[0].reminder, Some(2_000_000_000));
    shelf.remind(id, None).unwrap();
    assert_eq!(shelf.items()[0].value, "Revisar informe");
    assert_eq!(shelf.items()[0].reminder, None);
}
#[test]
fn failed_reminder_write_does_not_change_its_confirmed_due_date() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf.add(vec![Item::text("Prueba").unwrap()]).unwrap();
    let id = shelf.items()[0].id;
    shelf.remind(id, Some(100)).unwrap();
    fs::create_dir(dir.0.join("reminders.next")).unwrap();
    assert!(shelf.remind(id, None).is_err());
    assert_eq!(shelf.items()[0].reminder, Some(100));
}

#[test]
fn corrupt_reminders_are_not_silently_discarded_or_overwritten() {
    let dir = Directory::new();
    fs::write(dir.0.join("reminders.db"), b"broken").unwrap();
    assert!(Shelf::open(&dir.0).is_err());
    assert_eq!(fs::read(dir.0.join("reminders.db")).unwrap(), b"broken");
}
#[test]
fn relinking_preserves_reminder_and_removed_items_never_reappear() {
    let dir = Directory::new();
    let original = dir.0.join("a");
    let replacement = dir.0.join("b");
    fs::write(&original, b"original").unwrap();
    fs::write(&replacement, b"replacement").unwrap();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf
        .add(vec![Item::file(original.clone()).unwrap()])
        .unwrap();
    let id = shelf.items()[0].id;
    shelf.remind(id, Some(100)).unwrap();
    let before = shelf.items()[0].clone();
    let stored = fs::read(dir.0.join("shelf.db")).unwrap();
    fs::create_dir(dir.0.join("shelf.next")).unwrap();
    assert!(shelf.relink(id, replacement.clone()).is_err());
    assert_eq!(shelf.items()[0], before);
    assert_eq!(fs::read(dir.0.join("shelf.db")).unwrap(), stored);
    fs::remove_dir(dir.0.join("shelf.next")).unwrap();
    shelf.relink(id, replacement.clone()).unwrap();
    drop(shelf);
    let mut shelf = Shelf::open(&dir.0).unwrap();
    assert_eq!(shelf.items()[0].id, id);
    assert_eq!(shelf.items()[0].path(), Some(replacement.clone()));
    assert_eq!(shelf.items()[0].reminder, Some(100));
    shelf.remove(id).unwrap();
    drop(shelf);
    assert!(Shelf::open(&dir.0).unwrap().items().is_empty());
    assert_eq!(fs::read(original).unwrap(), b"original");
    assert_eq!(fs::read(replacement).unwrap(), b"replacement");
}
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "dynamicbar-shelf-test-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn content_and_section_survive_a_restart_without_copying_originals() {
    let dir = Directory::new();
    let original = dir.0.join("original áñ.txt");
    fs::write(&original, "original").unwrap();
    let path = dir.0.join("profile");
    let mut shelf = Shelf::open(&path).unwrap();
    shelf
        .add(vec![
            Item::text("  Nota áñ 🎵\nsegunda línea  ").unwrap(),
            Item::text("https://example.com/a?q=ñ").unwrap(),
            Item::file(original.clone()).unwrap(),
        ])
        .unwrap();
    shelf.section(Section::Shelf).unwrap();
    let saved = shelf.items().to_vec();
    assert_eq!(saved[0].kind, Kind::Text);
    assert_eq!(saved[1].kind, Kind::Link);
    assert_eq!(saved[2].path(), Some(original.clone()));
    drop(shelf);
    let shelf = Shelf::open(&path).unwrap();
    assert_eq!(shelf.items(), saved);
    assert_eq!(shelf.selected_section(), Section::Shelf);
    assert_eq!(fs::read_to_string(original).unwrap(), "original");
}

#[test]
fn missing_file_is_retained_and_can_be_relinked_or_removed_without_deletion() {
    let dir = Directory::new();
    let old = dir.0.join("old.txt");
    let new = dir.0.join("new.txt");
    fs::write(&old, "old").unwrap();
    fs::write(&new, "new").unwrap();
    let mut shelf = Shelf::open(&dir.0.join("profile")).unwrap();
    shelf.add(vec![Item::file(old.clone()).unwrap()]).unwrap();
    let id = shelf.items()[0].id;
    fs::remove_file(old).unwrap();
    assert!(!shelf.items()[0].available());
    shelf.relink(id, new.clone()).unwrap();
    assert!(shelf.items()[0].available());
    shelf.remove(id).unwrap();
    assert!(shelf.items().is_empty());
    assert!(new.exists());
}

#[test]
fn corrupt_or_unknown_data_is_preserved_and_never_treated_as_an_empty_shelf() {
    let dir = Directory::new();
    fs::write(dir.0.join("shelf.db"), b"unknown/truncated").unwrap();
    assert!(Shelf::open(&dir.0).is_err());
    assert_eq!(
        fs::read(dir.0.join("shelf.db")).unwrap(),
        b"unknown/truncated"
    );
}

#[test]
fn failed_save_leaves_committed_state_and_input_available_for_retry() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf.add(vec![Item::text("primera").unwrap()]).unwrap();
    let before = fs::read(dir.0.join("shelf.db")).unwrap();
    fs::create_dir(dir.0.join("shelf.next")).unwrap();
    assert!(shelf.add(vec![Item::text("segunda").unwrap()]).is_err());
    assert_eq!(shelf.items().len(), 1);
    assert_eq!(fs::read(dir.0.join("shelf.db")).unwrap(), before);
}

#[test]
fn validation_and_ids_do_not_silently_replace_content() {
    assert!(Item::text(" \n\t").is_err());
    assert!(Item::text("bad\0text").is_err());
    assert_eq!(Item::text("file:///C:/a").unwrap().kind, Kind::Text);
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf.add(vec![Item::text("a").unwrap()]).unwrap();
    let first = shelf.items()[0].id;
    shelf.remove(first).unwrap();
    shelf.add(vec![Item::text("a").unwrap()]).unwrap();
    assert!(shelf.items()[0].id > first);
}

#[cfg(windows)]
#[test]
fn only_one_instance_can_write_a_profile() {
    let dir = Directory::new();
    let shelf = Shelf::open(&dir.0).unwrap();
    assert!(Shelf::open(&dir.0).is_err());
    drop(shelf);
    assert!(Shelf::open(&dir.0).is_ok());
}

#[test]
fn every_truncated_profile_is_rejected_without_changing_its_bytes() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf
        .add(vec![
            Item::text("Primera áñ 🎵").unwrap(),
            Item::text("https://example.com").unwrap(),
        ])
        .unwrap();
    drop(shelf);
    let path = dir.0.join("shelf.db");
    let valid = fs::read(&path).unwrap();
    for len in 0..valid.len() {
        fs::write(&path, &valid[..len]).unwrap();
        assert!(Shelf::open(&dir.0).is_err(), "Accepted truncation at {len}");
        assert_eq!(fs::read(&path).unwrap(), &valid[..len]);
    }
    fs::write(&path, &valid).unwrap();
    assert_eq!(Shelf::open(&dir.0).unwrap().items().len(), 2);
}

#[test]
fn interrupted_temporary_writes_never_replace_committed_content_or_reminders() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf.add(vec![Item::text("Confirmado").unwrap()]).unwrap();
    let id = shelf.items()[0].id;
    shelf.remind(id, Some(2_000_000_000)).unwrap();
    drop(shelf);
    fs::write(dir.0.join("shelf.next"), b"interrupted").unwrap();
    fs::write(dir.0.join("reminders.next"), b"interrupted").unwrap();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    assert_eq!(shelf.items()[0].value, "Confirmado");
    assert_eq!(shelf.items()[0].reminder, Some(2_000_000_000));
    shelf
        .add(vec![Item::text("Después del reinicio").unwrap()])
        .unwrap();
    shelf.remind(id, None).unwrap();
    drop(shelf);
    let shelf = Shelf::open(&dir.0).unwrap();
    assert_eq!(shelf.items().len(), 2);
    assert_eq!(shelf.items()[0].reminder, None);
}

#[test]
fn reaching_capacity_never_evicts_saved_items() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    let items = (0..1000)
        .map(|i| Item::text(&format!("Elemento {i}")).unwrap())
        .collect();
    shelf.add(items).unwrap();
    let confirmed = shelf.items().to_vec();
    assert!(
        shelf
            .add(vec![Item::text("No expulsar los anteriores").unwrap()])
            .is_err()
    );
    assert_eq!(shelf.items(), confirmed);
    drop(shelf);
    assert_eq!(Shelf::open(&dir.0).unwrap().items(), confirmed);
}

#[test]
fn search_matches_all_words_case_insensitively_in_any_order() {
    let item = Item::text("Revisar INFORME\nMañana 🎵").unwrap();
    assert!(item.matches_query("  MAÑANA   informe "));
    assert!(item.matches_query("🎵 revisar"));
    assert!(!item.matches_query("informe lunes"));
    assert!(item.matches_query(" \t\n"));
}

#[test]
fn search_includes_urls_and_full_original_file_paths_without_modifying_items() {
    let link = Item::text("https://example.com/Proyectos/DynamicBar").unwrap();
    assert!(link.matches_query("dynamicbar EXAMPLE.COM"));
    let path = std::env::temp_dir()
        .join("DynamicBar-busqueda-original-inexistente")
        .join("Informe FINAL.pdf");
    let file = Item::file(path).unwrap();
    let before = file.clone();
    assert!(file.matches_query("inexistente final.PDF"));
    assert!(!file.matches_query("otro.pdf"));
    assert_eq!(file, before);
}

#[test]
fn editing_keeps_identity_reminder_and_persists_link_classification() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf.add(vec![Item::text("Antes").unwrap()]).unwrap();
    let id = shelf.items()[0].id;
    shelf.remind(id, Some(2_000_000_000)).unwrap();
    shelf.edit_text(id, "https://example.com/editado").unwrap();
    assert_eq!(shelf.items()[0].id, id);
    assert_eq!(shelf.items()[0].kind, Kind::Link);
    drop(shelf);
    let shelf = Shelf::open(&dir.0).unwrap();
    assert_eq!(shelf.items()[0].value, "https://example.com/editado");
    assert_eq!(shelf.items()[0].reminder, Some(2_000_000_000));
}

#[test]
fn editing_rejects_files_invalid_text_and_failed_writes_without_loss() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf
        .add(vec![
            Item::text("Confirmado").unwrap(),
            Item::file(dir.0.join("original.txt")).unwrap(),
        ])
        .unwrap();
    let id = shelf.items()[0].id;
    let confirmed = shelf.items().to_vec();
    assert!(shelf.edit_text(shelf.items()[1].id, "reemplazo").is_err());
    assert!(shelf.edit_text(id, " ").is_err());
    assert!(shelf.edit_text(999, "otro").is_err());
    fs::create_dir(dir.0.join("shelf.next")).unwrap();
    assert!(shelf.edit_text(id, "No confirmado").is_err());
    assert_eq!(shelf.items(), confirmed);
    drop(shelf);
    assert_eq!(Shelf::open(&dir.0).unwrap().items(), confirmed);
}

#[test]
fn undo_restores_position_id_and_reminder_after_other_changes() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf
        .add(vec![
            Item::text("a").unwrap(),
            Item::text("b").unwrap(),
            Item::text("c").unwrap(),
        ])
        .unwrap();
    let id = shelf.items()[1].id;
    shelf.remind(id, Some(100)).unwrap();
    shelf.remove(id).unwrap();
    let other = shelf.items()[0].id;
    shelf.remind(other, Some(200)).unwrap();
    shelf.add(vec![Item::text("d").unwrap()]).unwrap();
    assert!(shelf.can_undo_remove());
    assert_eq!(shelf.undo_remove().unwrap(), id);
    assert_eq!(shelf.items()[1].id, id);
    assert!(!shelf.can_undo_remove());
    drop(shelf);
    let shelf = Shelf::open(&dir.0).unwrap();
    assert_eq!(shelf.items()[1].reminder, Some(100));
    assert_eq!(shelf.items()[0].reminder, Some(200));
    assert_eq!(shelf.items()[3].value, "d");
}

#[test]
fn undo_failures_preserve_committed_items_and_retry_slot() {
    for blocked in ["reminders.next", "shelf.next"] {
        let dir = Directory::new();
        let mut shelf = Shelf::open(&dir.0).unwrap();
        shelf
            .add(vec![Item::text("a").unwrap(), Item::text("b").unwrap()])
            .unwrap();
        let id = shelf.items()[0].id;
        shelf.remind(id, Some(100)).unwrap();
        shelf.remove(id).unwrap();
        let confirmed = shelf.items().to_vec();
        fs::create_dir(dir.0.join(blocked)).unwrap();
        assert!(shelf.undo_remove().is_err());
        assert!(shelf.can_undo_remove());
        assert_eq!(shelf.items(), confirmed);
        drop(shelf);
        assert_eq!(Shelf::open(&dir.0).unwrap().items(), confirmed);
    }
}

#[test]
fn undo_is_only_for_latest_removal_and_does_not_survive_restart() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf
        .add(vec![Item::text("a").unwrap(), Item::text("b").unwrap()])
        .unwrap();
    let first = shelf.items()[0].id;
    let last = shelf.items()[1].id;
    shelf.remove(first).unwrap();
    shelf.remove(last).unwrap();
    assert_eq!(shelf.undo_remove().unwrap(), last);
    assert!(shelf.undo_remove().is_err());
    shelf.remove(last).unwrap();
    drop(shelf);
    let shelf = Shelf::open(&dir.0).unwrap();
    assert!(!shelf.can_undo_remove());
    assert!(shelf.items().is_empty());
}

#[test]
fn undo_at_capacity_never_evicts_another_item() {
    let dir = Directory::new();
    let mut shelf = Shelf::open(&dir.0).unwrap();
    shelf
        .add(
            (0..1000)
                .map(|i| Item::text(&format!("{i}")).unwrap())
                .collect(),
        )
        .unwrap();
    let id = shelf.items()[0].id;
    shelf.remove(id).unwrap();
    shelf.add(vec![Item::text("nuevo").unwrap()]).unwrap();
    let confirmed = shelf.items().to_vec();
    assert!(shelf.undo_remove().is_err());
    assert!(shelf.can_undo_remove());
    assert_eq!(shelf.items(), confirmed);
}

#[test]
fn reminder_views_separate_due_boundary_from_future_and_keep_all_order() {
    use dynamicbar_native_preview::shelf::{View, visible_items};
    let items = vec![
        Item {
            id: 1,
            reminder: Some(101),
            ..Item::text("futuro").unwrap()
        },
        Item {
            id: 2,
            reminder: Some(100),
            ..Item::text("ahora").unwrap()
        },
        Item {
            id: 3,
            reminder: None,
            ..Item::text("sin fecha").unwrap()
        },
        Item {
            id: 4,
            reminder: Some(90),
            ..Item::text("anterior").unwrap()
        },
    ];
    let ids = |view| {
        visible_items(&items, view, "", 100)
            .iter()
            .map(|i| i.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(View::All), [1, 2, 3, 4]);
    assert_eq!(ids(View::Pending), [4, 2]);
    assert_eq!(ids(View::Scheduled), [1]);
}

#[test]
fn reminder_view_search_and_stable_ties_do_not_modify_saved_order() {
    use dynamicbar_native_preview::shelf::{View, visible_items};
    let items = vec![
        Item {
            id: 7,
            reminder: Some(200),
            ..Item::text("Revisar A").unwrap()
        },
        Item {
            id: 3,
            reminder: Some(150),
            ..Item::text("Otro").unwrap()
        },
        Item {
            id: 2,
            reminder: Some(200),
            ..Item::text("Revisar B").unwrap()
        },
    ];
    let before = items.clone();
    assert_eq!(
        visible_items(&items, View::Scheduled, "REVISAR", 100)
            .iter()
            .map(|i| i.id)
            .collect::<Vec<_>>(),
        [7, 2]
    );
    assert!(visible_items(&items, View::Scheduled, "inexistente", 100).is_empty());
    assert_eq!(items, before);
}

#[test]
fn original_folder_is_only_derived_from_file_references() {
    let folder = std::env::temp_dir().join("dynamicbar-original-con espacios");
    let item = Item::file(folder.join("inexistente.txt")).unwrap();
    assert_eq!(item.parent_folder(), Some(folder));
    assert!(
        Item::text("https://example.com/folder")
            .unwrap()
            .parent_folder()
            .is_none()
    );
    assert!(Item::text("texto").unwrap().parent_folder().is_none());
}
