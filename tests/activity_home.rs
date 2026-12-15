use dynamicbar_native_preview::{activity, preferences::CompactSize};
#[test]
fn home_caption_keeps_clock_and_weather_readable() {
    assert_eq!(activity::text("Inicio · 09:41 · 18°"), "09:41 · 18°");
    for step in 0..=8 {
        for unread in [false, true] {
            let width = CompactSize::from_step(step).width(true);
            let (left, right) = activity::clock_bounds(width, unread);
            assert!(left > 90 && right < width && right - left == 48);
            if unread {
                assert!(right <= width - 72);
            }
        }
    }
}
