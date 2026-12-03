#[derive(Clone, Copy, Debug, Default)]
pub struct Transition {
    from: f32,
    target: f32,
    started: u64,
    duration: u64,
}
impl Transition {
    pub fn value(self, now: u64) -> f32 {
        if self.duration == 0 {
            return self.target;
        }
        let t = (now.saturating_sub(self.started) as f32 / self.duration as f32).min(1.0);
        self.from + (self.target - self.from) * (1.0 - (1.0 - t).powi(3))
    }
    pub fn set(&mut self, target: bool, now: u64, duration: u64) {
        let target = f32::from(target);
        if target == self.target && duration != 0 {
            return;
        }
        *self = Self {
            from: self.value(now),
            target,
            started: now,
            duration,
        };
    }
    pub fn active(self, now: u64) -> bool {
        self.duration != 0
            && self.from != self.target
            && now.saturating_sub(self.started) < self.duration
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reversal_starts_at_the_visible_value_and_settles() {
        let mut state = Transition::default();
        state.set(true, 100, 120);
        assert_eq!(state.value(100), 0.0);
        assert_eq!(state.value(160), 0.875);
        state.set(false, 160, 120);
        assert_eq!(state.value(160), 0.875);
        assert!(state.active(200));
        assert_eq!(state.value(280), 0.0);
        assert!(!state.active(280));
    }
    #[test]
    fn repeated_target_does_not_restart_and_reduced_motion_finishes_immediately() {
        let mut state = Transition::default();
        state.set(true, 0, 90);
        state.set(true, 80, 90);
        assert_eq!(state.value(90), 1.0);
        assert!(!state.active(90));
        state.set(false, 100, 0);
        assert_eq!(state.value(100), 0.0);
        assert!(!state.active(100));
    }
}
