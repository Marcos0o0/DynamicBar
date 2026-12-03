use dynamicbar_native_preview::{
    shelf::{Item, Kind, Shelf},
    shelf_transfer,
};
use std::{fs, path::PathBuf};
fn fixture() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "dynamicbar-transfer-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::create_dir_all(&path).unwrap();
    path
}
#[test]
fn declared_text_urls_round_trip_without_reclassification() {
    let root = fixture();
    {
        let mut item = Item::text("https://example.test/legacy").unwrap();
        item.kind = Kind::Text;
        let path = root.join("legacy.dynamicbar");
        shelf_transfer::export(&path, &[item.clone()]).unwrap();
        assert_eq!(shelf_transfer::read(&path).unwrap(), vec![item.clone()]);
        let mut shelf = Shelf::open(&root).unwrap();
        assert_eq!(shelf.preview_import(&[item.clone()], 1).unwrap().added, 1);
        shelf.import(vec![item]).unwrap();
        drop(shelf);
        assert_eq!(Shelf::open(&root).unwrap().items()[0].kind, Kind::Text);
    }
    assert!(root.starts_with(std::env::temp_dir()));
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn import_preview_counts_only_new_content_and_never_writes() {
    let root = fixture();
    {
        let mut shelf = Shelf::open(&root).unwrap();
        shelf.add(vec![Item::text("keep").unwrap()]).unwrap();
        let id = shelf.items()[0].id;
        shelf.remind(id, Some(900)).unwrap();
        let before = fs::read(root.join("shelf.db")).unwrap();
        let dates = fs::read(root.join("reminders.db")).unwrap();
        let mut duplicate = Item::text("keep").unwrap();
        duplicate.reminder = Some(1);
        let mut pending = Item::text("new").unwrap();
        pending.reminder = Some(100);
        let mut scheduled = Item::file(root.join("missing.pdf")).unwrap();
        scheduled.reminder = Some(101);
        let incoming = vec![duplicate, pending.clone(), pending, scheduled];
        let preview = shelf.preview_import(&incoming, 100).unwrap();
        assert_eq!(
            (
                preview.added,
                preview.duplicates,
                preview.files,
                preview.pending,
                preview.scheduled
            ),
            (2, 2, 1, 1, 1)
        );
        assert_eq!(fs::read(root.join("shelf.db")).unwrap(), before);
        assert_eq!(fs::read(root.join("reminders.db")).unwrap(), dates);
        assert!(!root.join("missing.pdf").exists());
        assert_eq!(shelf.import(incoming).unwrap(), preview.added);
        assert_eq!(shelf.items()[0].reminder, Some(900));
        let preview = shelf.preview_import(shelf.items(), 100).unwrap();
        assert_eq!(
            (
                preview.added,
                preview.duplicates,
                preview.files,
                preview.pending,
                preview.scheduled
            ),
            (0, 3, 0, 0, 0)
        );
    }
    assert!(root.starts_with(std::env::temp_dir()));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn import_preview_rejects_invalid_or_oversized_content_before_confirmation() {
    let root = fixture();
    {
        let shelf = Shelf::open(&root).unwrap();
        let mut invalid = Item::text("invalid").unwrap();
        invalid.reminder = Some(0);
        assert!(shelf.preview_import(&[invalid], 100).is_err());
        let oversized: Vec<_> = (0..129)
            .map(|n| Item::text(&format!("{n:03}{}", "x".repeat(65533))).unwrap())
            .collect();
        assert!(shelf.preview_import(&oversized, 100).is_err());
        assert!(!root.join("shelf.db").exists());
        assert!(!root.join("reminders.db").exists());
        let too_many = vec![Item::text("same").unwrap(); 1001];
        assert!(shelf.preview_import(&too_many, 100).is_err());
    }
    assert!(root.starts_with(std::env::temp_dir()));
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn roundtrip_preserves_content_types_and_reminders_without_copying_files() {
    let root = fixture();
    {
        let mut shelf = Shelf::open(&root.join("from")).unwrap();
        shelf
            .add(vec![
                Item::text("Texto 🎵\nsegunda línea").unwrap(),
                Item::text("https://example.test").unwrap(),
                Item::file(root.join("missing.pdf")).unwrap(),
            ])
            .unwrap();
        let id = shelf.items()[0].id;
        shelf.remind(id, Some(42)).unwrap();
        let backup = root.join("items.dynamicbar");
        shelf_transfer::export(&backup, shelf.items()).unwrap();
        let imported = shelf_transfer::read(&backup).unwrap();
        let mut target = Shelf::open(&root.join("to")).unwrap();
        assert_eq!(target.import(imported).unwrap(), 3);
        assert_eq!(target.items()[0].reminder, Some(42));
        assert_eq!(target.items()[0].value, "Texto 🎵\nsegunda línea");
        assert!(!root.join("missing.pdf").exists());
        assert_eq!(
            target
                .import(shelf_transfer::read(&backup).unwrap())
                .unwrap(),
            0
        );
    }
    let loaded = Shelf::open(&root.join("to")).unwrap();
    assert_eq!(loaded.items()[0].reminder, Some(42));
    drop(loaded);
    assert!(root.starts_with(std::env::temp_dir()));
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn merge_keeps_existing_and_validates_everything_before_writing() {
    let root = fixture();
    {
        let mut shelf = Shelf::open(&root).unwrap();
        shelf.add(vec![Item::text("keep").unwrap()]).unwrap();
        let id = shelf.items()[0].id;
        shelf.remind(id, Some(123)).unwrap();
        let mut duplicate = Item::text("keep").unwrap();
        duplicate.reminder = Some(456);
        assert_eq!(
            shelf
                .import(vec![
                    duplicate,
                    Item::text("new").unwrap(),
                    Item::text("new").unwrap()
                ])
                .unwrap(),
            1
        );
        assert_eq!(shelf.items()[0].reminder, Some(123));
        assert_eq!(shelf.items()[0].id, id);
        let before = shelf.items().to_vec();
        let mut bad = Item::text("bad").unwrap();
        bad.reminder = Some(0);
        assert!(
            shelf
                .import(vec![Item::text("not committed").unwrap(), bad])
                .is_err()
        );
        assert_eq!(shelf.items(), before);
    }
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn malformed_and_truncated_backups_rejected_and_exports_never_overwrite() {
    let root = fixture();
    let path = root.join("data.dynamicbar");
    shelf_transfer::export(&path, &[Item::text("hello").unwrap()]).unwrap();
    let good = fs::read(&path).unwrap();
    assert!(shelf_transfer::export(&path, &[]).is_err());
    assert_eq!(fs::read(&path).unwrap(), good);
    for end in 0..good.len() {
        fs::write(&path, &good[..end]).unwrap();
        assert!(shelf_transfer::read(&path).is_err());
    }
    let mut trailing = good.clone();
    trailing.push(0);
    fs::write(&path, trailing).unwrap();
    assert!(shelf_transfer::read(&path).is_err());
    let mut wrong = good;
    wrong[0] = 0;
    fs::write(&path, wrong).unwrap();
    assert!(shelf_transfer::read(&path).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_main_commit_restores_reminders_before_ids_can_be_reused() {
    let root = fixture();
    {
        let mut shelf = Shelf::open(&root).unwrap();
        shelf.add(vec![Item::text("keep").unwrap()]).unwrap();
        let mut incoming = Item::text("incoming").unwrap();
        incoming.reminder = Some(123);
        fs::create_dir(root.join("shelf.next")).unwrap();
        assert!(shelf.import(vec![incoming]).is_err());
        assert_eq!(shelf.items().len(), 1);
        fs::remove_dir(root.join("shelf.next")).unwrap();
        shelf.add(vec![Item::text("unrelated").unwrap()]).unwrap();
    }
    let shelf = Shelf::open(&root).unwrap();
    assert_eq!(shelf.items()[1].value, "unrelated");
    assert_eq!(shelf.items()[1].reminder, None);
    drop(shelf);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn capacity_failure_is_all_or_nothing_and_same_items_can_be_imported_when_full() {
    let root = fixture();
    {
        let mut shelf = Shelf::open(&root).unwrap();
        shelf
            .add(
                (0..999)
                    .map(|n| Item::text(&format!("entry {n}")).unwrap())
                    .collect(),
            )
            .unwrap();
        assert!(
            shelf
                .import(vec![
                    Item::text("extra 1").unwrap(),
                    Item::text("extra 2").unwrap()
                ])
                .is_err()
        );
        assert_eq!(shelf.items().len(), 999);
        assert_eq!(
            shelf.import(vec![Item::text("extra 1").unwrap()]).unwrap(),
            1
        );
        assert_eq!(
            shelf.import(vec![Item::text("entry 0").unwrap()]).unwrap(),
            0
        );
    }
    fs::remove_dir_all(root).unwrap();
}
