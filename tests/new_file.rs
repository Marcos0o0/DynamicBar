use dynamicbar_native_preview::new_file::{NewFile, write_new};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "dynamicbar-new-file-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        assert_eq!(self.0.parent(), Some(std::env::temp_dir().as_path()));
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn output_appears_only_after_commit_and_aborting_cleans_the_partial() {
    let root = Folder::new();
    let path = root.0.join("á 🎵.dynamicbar");
    {
        let mut file = NewFile::create(&path).unwrap();
        file.write_all(b"first ").unwrap();
        assert!(!path.exists());
        file.write_all(b"second").unwrap();
        assert!(!path.exists());
        file.commit().unwrap();
    }
    assert_eq!(fs::read(&path).unwrap(), b"first second");
    let cancelled = root.0.join("cancelled.png");
    {
        let mut file = NewFile::create(&cancelled).unwrap();
        file.write_all(b"partial").unwrap();
    }
    assert!(!cancelled.exists());
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
}

#[test]
fn destination_created_during_preparation_is_never_overwritten_or_deleted() {
    let root = Folder::new();
    let path = root.0.join("race.png");
    let mut file = NewFile::create(&path).unwrap();
    file.write_all(b"our result").unwrap();
    fs::write(&path, b"other result").unwrap();
    assert!(file.commit().is_err());
    assert_eq!(fs::read(&path).unwrap(), b"other result");
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
    assert!(write_new(&path, b"replace").is_err());
    assert_eq!(fs::read(&path).unwrap(), b"other result");
    let directory = root.0.join("folder.png");
    let mut file = NewFile::create(&directory).unwrap();
    file.write_all(b"data").unwrap();
    fs::create_dir(&directory).unwrap();
    assert!(file.commit().is_err());
    assert!(directory.is_dir());
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 2);
}

#[test]
fn independent_preparations_and_missing_parent_keep_other_outputs_intact() {
    let root = Folder::new();
    let path = root.0.join("same.png");
    let mut first = NewFile::create(&path).unwrap();
    let mut second = NewFile::create(&path).unwrap();
    first.write_all(b"winner").unwrap();
    second.write_all(b"loser").unwrap();
    first.commit().unwrap();
    assert!(second.commit().is_err());
    assert_eq!(fs::read(&path).unwrap(), b"winner");
    assert!(write_new(&root.0.join("missing\0.png"), b"bad").is_err());
    assert!(write_new(&root.0.join("missing").join("file.png"), b"bad").is_err());
    write_new(&root.0.join("empty.png"), b"").unwrap();
    assert_eq!(fs::read_dir(&root.0).unwrap().count(), 2);
}

#[cfg(windows)]
#[test]
fn deep_destination_folders_publish_without_the_legacy_path_limit() {
    let root = Folder::new();
    let parent = root
        .0
        .join("a".repeat(70))
        .join("b".repeat(70))
        .join("c".repeat(70))
        .join("d".repeat(70));
    fs::create_dir_all(&parent).unwrap();
    let path = parent.join("salida á.png");
    assert!(path.as_os_str().len() > 260);
    write_new(&path, b"complete").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"complete");
    assert_eq!(fs::read_dir(&parent).unwrap().count(), 1);
}
