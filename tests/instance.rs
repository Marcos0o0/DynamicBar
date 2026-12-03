#![cfg(windows)]
use dynamicbar_native_preview::instance::{Instance, is_busy};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static SERIAL: AtomicU64 = AtomicU64::new(0);
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "dynamicbar-instance-{}-{}",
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
fn only_one_instance_owns_a_profile_and_a_stale_file_does_not_block_restart() {
    let dir = Directory::new();
    let first = Instance::lock(&dir.0).unwrap();
    let second = Instance::lock(&dir.0);
    assert!(second.is_err());
    assert!(is_busy(&second.err().unwrap()));
    drop(first);
    assert!(dir.0.join("instance.lock").exists());
    assert!(Instance::lock(&dir.0).is_ok());
}
#[test]
fn demo_and_real_profiles_can_coexist() {
    let dir = Directory::new();
    let real = Instance::lock(&dir.0.join("profile")).unwrap();
    let demo = Instance::lock(&dir.0.join("demo")).unwrap();
    drop((real, demo));
}
#[test]
fn permission_and_corruption_errors_are_not_mislabeled_as_another_instance() {
    assert!(!is_busy(&std::io::Error::from_raw_os_error(5)));
    assert!(!is_busy(&std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        "corrupt"
    )));
}
