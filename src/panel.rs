#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Music,
    Time,
    Copies,
    Shelf,
    Notices,
    System,
}

impl View {
    pub fn for_playback(playing: bool) -> Self {
        if playing { Self::Music } else { Self::System }
    }
    /// Header bounds in DIPs, shared by the controls owned by both panels.
    pub fn navigation_bounds(self) -> (i32, i32, i32, i32) {
        let (left, width) = match self {
            Self::Music => (82, 54),
            Self::Time => (138, 54),
            Self::Copies => (194, 52),
            Self::Shelf => (248, 82),
            Self::Notices => (332, 100),
            Self::System => (32, 48),
        };
        (left, 14, width, 28)
    }
    pub fn command(self) -> u32 {
        match self {
            Self::Music => 110,
            Self::Shelf => 130,
            Self::Time => 141,
            Self::Copies => 142,
            Self::Notices => 143,
            Self::System => 144,
        }
    }
    pub fn from_command(id: u32) -> Option<Self> {
        [
            Self::Music,
            Self::Time,
            Self::Copies,
            Self::Shelf,
            Self::Notices,
            Self::System,
        ]
        .into_iter()
        .find(|view| view.command() == id)
    }
}

pub fn reveal(progress: f32) -> f32 {
    let p = ((progress - 0.05) / 0.70).clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

pub fn content_offset(
    current: dynamicbar_native_preview::state::Bounds,
    expanded: dynamicbar_native_preview::state::Bounds,
    dpi: u32,
    progress: f32,
) -> (f32, f32) {
    let factor = dpi.max(96) as f32 / 96.0;
    (
        (expanded.x - current.x) as f32 / factor,
        (8.0 * (1.0 - reveal(progress)) * factor).round() / factor,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn expanded_content_keeps_its_screen_anchor_on_whole_physical_pixels() {
        use dynamicbar_native_preview::{position::place, state::Bounds};
        for dpi in [96, 120, 144, 192] {
            let scale = |v| (v * dpi + 48) / 96;
            for work_width in [1919, 1920] {
                let work = Bounds {
                    x: -1920,
                    y: 0,
                    width: work_width,
                    height: 1080,
                };
                for fraction in [0, 250, 500, 1000] {
                    let expanded = place(work, scale(584), scale(352), 0, fraction);
                    for width in (scale(584) - 7)..=scale(584) {
                        let current = place(work, width, scale(352) - 2, 0, fraction);
                        let (x, y) = super::content_offset(current, expanded, dpi as u32, 0.81);
                        let physical_x = x * dpi as f32 / 96.0;
                        let physical_y = y * dpi as f32 / 96.0;
                        assert!(
                            (current.x as f32 + physical_x - expanded.x as f32).abs() < 0.001,
                            "Expanded text must not drift when the window grows: {dpi}/{work_width}/{fraction}/{width}"
                        );
                        assert!((physical_x - physical_x.round()).abs() < 0.001);
                        assert!((physical_y - physical_y.round()).abs() < 0.001);
                    }
                }
            }
        }
    }

    #[test]
    fn content_is_revealed_during_opening_and_reverses_at_the_same_geometry() {
        assert_eq!(super::reveal(0.0), 0.0);
        assert!(super::reveal(0.25) > 0.1);
        assert!(super::reveal(0.50) > 0.65);
        assert_eq!(super::reveal(0.75), 1.0);
        assert_eq!(super::reveal(1.0), 1.0);
        assert_eq!(super::reveal(-1.0), 0.0);
    }
}

#[cfg(test)]
mod home_tests {
    use super::View;
    #[test]
    fn playback_routes_to_music_only_when_actually_playing() {
        assert_eq!(View::for_playback(true), View::Music);
        assert_eq!(View::for_playback(false), View::System);
        assert_eq!(View::System.navigation_bounds().0, 32);
    }
}
