/// Captures the timeline identity so a gesture cannot seek a replacement track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeekTarget {
    pub generation: u64,
    pub start: i64,
    pub end: i64,
}

impl SeekTarget {
    pub fn shifted(self, current: Option<Self>, position: i64, delta: i64) -> Option<i64> {
        if current != Some(self) || self.end <= self.start {
            return None;
        }
        Some(
            (i128::from(position) + i128::from(delta))
                .clamp(i128::from(self.start), i128::from(self.end)) as i64,
        )
    }
    pub fn position(self, step: u16) -> Option<i64> {
        let duration = i128::from(self.end) - i128::from(self.start);
        (duration > 0)
            .then(|| (i128::from(self.start) + duration * i128::from(step.min(1000)) / 1000) as i64)
    }

    pub fn step(self, position: i64) -> u16 {
        let duration = i128::from(self.end) - i128::from(self.start);
        if duration <= 0 {
            return 0;
        }
        ((i128::from(position) - i128::from(self.start)).clamp(0, duration) * 1000 / duration)
            as u16
    }

    pub fn finish(self, current: Option<Self>, step: u16) -> Option<i64> {
        (current == Some(self))
            .then(|| self.position(step))
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relative_skip_is_exact_clamped_and_rejects_stale_timelines() {
        let target = SeekTarget {
            generation: 7,
            start: 500,
            end: 500_000_500,
        };
        assert_eq!(
            target.shifted(Some(target), 25_000_500, 100_000_000),
            Some(125_000_500)
        );
        assert_eq!(
            target.shifted(Some(target), 25_000_500, -100_000_000),
            Some(500)
        );
        assert_eq!(
            target.shifted(Some(target), 490_000_500, 100_000_000),
            Some(target.end)
        );
        assert_eq!(target.shifted(None, 0, 1), None);
        assert_eq!(
            target.shifted(
                Some(SeekTarget {
                    generation: 8,
                    ..target
                }),
                0,
                1
            ),
            None
        );
    }
    #[test]
    fn offsets_and_clamps() {
        let target = SeekTarget {
            generation: 1,
            start: 100,
            end: 1100,
        };
        assert_eq!(target.position(500), Some(600));
        assert_eq!(target.position(2000), Some(1100));
        assert_eq!(target.step(-50), 0);
        assert_eq!(target.step(600), 500);
        assert_eq!(target.step(5000), 1000);
    }
    #[test]
    fn rejects_replaced_track_or_range() {
        let target = SeekTarget {
            generation: 1,
            start: 0,
            end: 100,
        };
        assert_eq!(target.finish(Some(target), 500), Some(50));
        assert_eq!(target.finish(None, 500), None);
        assert_eq!(
            target.finish(
                Some(SeekTarget {
                    generation: 2,
                    ..target
                }),
                500
            ),
            None
        );
        assert_eq!(
            target.finish(Some(SeekTarget { end: 200, ..target }), 500),
            None
        );
    }
    #[test]
    fn handles_extreme_and_invalid_ranges() {
        let target = SeekTarget {
            generation: 0,
            start: i64::MIN,
            end: i64::MAX,
        };
        assert_eq!(target.position(1000), Some(i64::MAX));
        assert_eq!(target.position(0), Some(i64::MIN));
        assert_eq!(
            SeekTarget {
                start: 2,
                end: 1,
                ..target
            }
            .position(0),
            None
        );
    }
}
