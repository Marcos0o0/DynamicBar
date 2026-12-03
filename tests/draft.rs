use dynamicbar_native_preview::draft;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static SERIAL: AtomicU64 = AtomicU64::new(0);
struct Folder(PathBuf);
impl Folder {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "dynamicbar-draft-test-{}-{}",
            std::process::id(),
            SERIAL.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        assert!(self.0.starts_with(std::env::temp_dir()));
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn keeps_exact_text_across_load_and_separates_demo() {
    let folder = Folder::new();
    let text = "  idea 🎵\r\nmañana\nhttps://example.com/  ";
    assert_eq!(draft::load(&folder.0).unwrap(), None);
    draft::save(&folder.0, text).unwrap();
    assert_eq!(draft::load(&folder.0).unwrap().as_deref(), Some(text));
    assert_eq!(draft::load(&folder.0.join("demo")).unwrap(), None);
    draft::clear(&folder.0).unwrap();
    draft::clear(&folder.0).unwrap();
    assert_eq!(draft::load(&folder.0).unwrap(), None);
}

#[test]
fn rejects_invalid_input_without_overwriting_the_saved_draft() {
    let folder = Folder::new();
    draft::save(&folder.0, "anterior").unwrap();
    for text in [
        " ".to_owned(),
        "a\0b".into(),
        "x".repeat(65537),
        "🎵".repeat(16385),
    ] {
        assert!(draft::save(&folder.0, &text).is_err());
        assert_eq!(draft::load(&folder.0).unwrap().as_deref(), Some("anterior"));
    }
    assert!(draft::save(&folder.0.join("draft.db"), "nuevo").is_err());
    assert_eq!(draft::load(&folder.0).unwrap().as_deref(), Some("anterior"));
}

#[test]
fn corrupt_and_oversized_files_are_not_silently_discarded() {
    let folder = Folder::new();
    for bytes in [
        b"broken".to_vec(),
        [b"DBDRAFT1".as_slice(), &1u32.to_le_bytes(), &[255]].concat(),
        vec![0; 65549],
    ] {
        fs::write(folder.0.join("draft.db"), &bytes).unwrap();
        assert!(draft::load(&folder.0).is_err());
        assert_eq!(fs::read(folder.0.join("draft.db")).unwrap(), bytes);
    }
    fs::remove_file(folder.0.join("draft.db")).unwrap();
    fs::create_dir(folder.0.join("draft.db")).unwrap();
    assert!(draft::clear(&folder.0).is_err());
    assert!(folder.0.join("draft.db").is_dir());
}
