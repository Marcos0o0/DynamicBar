use crate::{preferences::CompactSize, state::Bounds};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dock {
    #[default]
    Top,
    Left,
    Right,
}

impl Dock {
    pub fn dragged(self, work: Bounds, cursor: (i32, i32), margin: i32, retention: i32) -> Self {
        near_edge(work, cursor, margin).unwrap_or_else(|| match self {
            Self::Left
                if i64::from(cursor.0) <= i64::from(work.x) + i64::from(retention.max(margin)) =>
            {
                Self::Left
            }
            Self::Right
                if i64::from(cursor.0)
                    >= i64::from(work.x) + i64::from(work.width)
                        - i64::from(retention.max(margin)) =>
            {
                Self::Right
            }
            _ => Self::Top,
        })
    }
    pub fn code(self) -> u16 {
        match self {
            Self::Top => 0,
            Self::Left => 1,
            Self::Right => 2,
        }
    }

    pub fn from_code(code: u16) -> Option<Self> {
        match code {
            0 => Some(Self::Top),
            1 => Some(Self::Left),
            2 => Some(Self::Right),
            _ => None,
        }
    }

    pub fn size(self, occupied: bool, size: CompactSize, progress: f32) -> (f32, f32) {
        let p = finite_progress(progress);
        let p = p * p * (3.0 - 2.0 * p);
        let compact = match self {
            Self::Top => (size.width(occupied) as f32, 40.0),
            Self::Left | Self::Right => (
                64.0,
                match size {
                    CompactSize::Small => 104.0,
                    CompactSize::Medium => 112.0,
                    CompactSize::Large => 120.0,
                },
            ),
        };
        (
            compact.0 + (584.0 - compact.0) * p,
            compact.1 + (352.0 - compact.1) * p,
        )
    }

    pub fn hint_bounds(self, bounds: Bounds, dpi: u32) -> Bounds {
        let scale =
            |value: i32| ((i64::from(value) * i64::from(dpi.clamp(96, 768)) + 48) / 96) as i32;
        let thin = scale(4).min(bounds.width.max(1)).min(bounds.height.max(1));
        let long = scale(36)
            .min(if self == Self::Top {
                bounds.width
            } else {
                bounds.height
            })
            .max(1);
        let (x, y, width, height) = match self {
            Self::Top => (
                bounds.x.saturating_add((bounds.width - long) / 2),
                bounds.y,
                long,
                thin,
            ),
            Self::Left => (
                bounds.x,
                bounds.y.saturating_add((bounds.height - long) / 2),
                thin,
                long,
            ),
            Self::Right => (
                bounds.x.saturating_add(bounds.width - thin),
                bounds.y.saturating_add((bounds.height - long) / 2),
                thin,
                long,
            ),
        };
        Bounds {
            x,
            y,
            width,
            height,
        }
    }

    pub fn reveal_hit(self, bounds: Bounds, cursor: (i32, i32), margin: i32) -> bool {
        let (x, y) = (i64::from(cursor.0), i64::from(cursor.1));
        let (left, top) = (i64::from(bounds.x), i64::from(bounds.y));
        let (right, bottom) = (
            left + i64::from(bounds.width),
            top + i64::from(bounds.height),
        );
        let margin = i64::from(margin.max(1));
        x >= left
            && x < right
            && y >= top
            && y < bottom
            && match self {
                Self::Top => y < top + margin,
                Self::Left => x < left + margin,
                Self::Right => x >= right - margin,
            }
    }

    pub fn place(
        self,
        work: Bounds,
        width: i32,
        height: i32,
        x_fraction: u16,
        y_fraction: u16,
    ) -> Bounds {
        let width = width.clamp(1, work.width.max(1));
        let height = height.clamp(1, work.height.max(1));
        if self == Self::Top {
            return crate::position::place(
                work,
                width,
                height,
                crate::position::vertical_inset(work, height, y_fraction),
                x_fraction,
            );
        }
        let x = i64::from(work.x)
            + if self == Self::Right {
                (i64::from(work.width) - i64::from(width)).max(0)
            } else {
                0
            };
        let y = i64::from(work.y)
            + (i64::from(work.height) - i64::from(height)).max(0) * i64::from(y_fraction.min(1000))
                / 1000;
        Bounds {
            x: x.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            y: y.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
            width,
            height,
        }
    }

    pub fn content_offset(
        self,
        current: Bounds,
        expanded: Bounds,
        dpi: u32,
        progress: f32,
    ) -> (f32, f32) {
        let factor = dpi.max(96) as f32 / 96.0;
        let p = ((finite_progress(progress) - 0.05) / 0.70).clamp(0.0, 1.0);
        let reveal = p * p * (3.0 - 2.0 * p);
        let slide = (8.0 * (1.0 - reveal) * factor).round() / factor;
        let x = (i64::from(expanded.x) - i64::from(current.x)) as f32 / factor;
        let y = (i64::from(expanded.y) - i64::from(current.y)) as f32 / factor;
        match self {
            Self::Top => (x, slide),
            Self::Left => (x + slide, y),
            Self::Right => (x - slide, y),
        }
    }

    pub fn outline(self, width: f32, height: f32) -> Vec<(f32, f32)> {
        self.outline_rounded(width, height, 0)
    }
    pub fn outline_rounded(self, width: f32, height: f32, rounding: u8) -> Vec<(f32, f32)> {
        if self == Self::Top {
            return crate::visual::bar_outline_rounded(width, height, rounding);
        }
        let inset = 20.0_f32.min(height * 0.2);
        let side_inset = inset.min(8.0);
        // Keep the upright navigation inside the side silhouette's shoulders.
        let remap = |x: f32| {
            if inset <= 0.0 {
                x
            } else if x < inset {
                x * side_inset / inset
            } else if x > height - inset {
                height - (height - x) * side_inset / inset
            } else {
                side_inset + (x - inset) * (height - 2.0 * side_inset) / (height - 2.0 * inset)
            }
        };
        crate::visual::bar_outline_rounded(height, width, rounding)
            .into_iter()
            .map(|(x, y)| (if self == Self::Left { y } else { width - y }, remap(x)))
            .collect()
    }
}

fn finite_progress(progress: f32) -> f32 {
    if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub fn near_edge(work: Bounds, cursor: (i32, i32), margin: i32) -> Option<Dock> {
    let margin = i64::from(margin.max(0));
    if i64::from(cursor.1) <= i64::from(work.y) + margin {
        return Some(Dock::Top);
    }
    let left = (i64::from(cursor.0) - i64::from(work.x)).max(0);
    let right = (i64::from(work.x) + i64::from(work.width) - i64::from(cursor.0)).max(0);
    if left <= margin && left <= right {
        Some(Dock::Left)
    } else if right <= margin {
        Some(Dock::Right)
    } else {
        None
    }
}
