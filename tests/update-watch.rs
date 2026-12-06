#[path = "../src/update_watch.rs"]
mod update_watch;

use std::time::Duration;
use update_watch::{FIRST_CHECK, NEXT_CHECK, Watch};

#[test]
fn checks_wait_then_repeat_infrequently() {
    assert_eq!(FIRST_CHECK, Duration::from_secs(60));
    assert_eq!(NEXT_CHECK, Duration::from_secs(6 * 60 * 60));
}

#[test]
fn only_strictly_newer_valid_versions_notify_once() {
    let mut watch = Watch::new("0.4.1");
    for output in [
        "current",
        "no-key",
        "unavailable",
        "available|0.4.1",
        "available|0.3.9",
        "available|01.4.2",
        "available|0.4.2-rc1",
        "available|0.4.2\nsecret",
        "available|10000.0.0",
        "available|0.4.2\n\n",
        " available|0.4.2",
    ] {
        assert_eq!(watch.accept(output), None, "{output}");
    }
    assert_eq!(watch.accept("available|0.4.2\r\n"), Some("0.4.2".into()));
    assert_eq!(watch.accept("available|0.4.2"), None);
    assert_eq!(watch.accept("available|0.4.3"), Some("0.4.3".into()));
    assert_eq!(watch.accept("available|0.4.2"), None);
    assert_eq!(watch.accept("available|0.10.0"), Some("0.10.0".into()));
}

#[test]
fn invalid_current_version_cannot_notify() {
    let mut watch = Watch::new("invalid");
    assert_eq!(watch.accept("available|0.4.2"), None);
}
