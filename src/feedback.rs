use std::time::{Duration, Instant};

/// One short attention cue; None means the frame clock can stop.
pub fn notice_pulse(elapsed: Duration) -> Option<f32> {
    let ms = elapsed.as_secs_f32() * 1000.0;
    if ms >= 650.0 {
        return None;
    }
    let t = if ms < 120.0 {
        ms / 120.0
    } else {
        (650.0 - ms) / 530.0
    };
    Some(t * t * (3.0 - 2.0 * t))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyKind {
    Text,
    Image,
}
impl CopyKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Texto copiado",
            Self::Image => "Imagen copiada",
        }
    }
}

#[derive(Default)]
pub struct CopyFeedback {
    active: Option<(CopyKind, Instant)>,
}
impl CopyFeedback {
    pub fn notify(&mut self, kind: CopyKind, now: Instant, allowed: bool) {
        self.active = allowed.then_some((kind, now));
    }
    pub fn dismiss(&mut self) {
        self.active = None;
    }
    pub fn current(&self, now: Instant) -> Option<CopyKind> {
        let (kind, at) = self.active?;
        (now.saturating_duration_since(at) < Duration::from_secs(2)).then_some(kind)
    }
    pub fn delay(&self, now: Instant) -> Option<u32> {
        let (_, at) = self.active?;
        let left = Duration::from_secs(2).saturating_sub(now.saturating_duration_since(at));
        (!left.is_zero()).then(|| (left.as_millis() + 1).clamp(10, 2000) as u32)
    }
}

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
    fn copy_confirmation_expires_and_a_new_copy_replaces_it_without_a_queue() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut feedback = CopyFeedback::default();
        assert_eq!(feedback.current(now), None);
        assert_eq!(feedback.delay(now), None);
        feedback.notify(CopyKind::Text, now, true);
        assert_eq!(feedback.current(now), Some(CopyKind::Text));
        assert_eq!(feedback.delay(now), Some(2000));
        feedback.notify(CopyKind::Image, now + Duration::from_secs(1), true);
        assert_eq!(
            feedback.current(now + Duration::from_secs(2)),
            Some(CopyKind::Image)
        );
        assert_eq!(feedback.current(now + Duration::from_secs(3)), None);
        assert_eq!(feedback.delay(now + Duration::from_secs(3)), None);
        assert_eq!(CopyKind::Text.label(), "Texto copiado");
        assert_eq!(CopyKind::Image.label(), "Imagen copiada");
    }

    #[test]
    fn suppressed_or_dismissed_copy_confirmations_do_not_replay() {
        let now = std::time::Instant::now();
        let mut feedback = CopyFeedback::default();
        feedback.notify(CopyKind::Text, now, false);
        assert_eq!(feedback.current(now), None);
        feedback.notify(CopyKind::Text, now, true);
        feedback.notify(CopyKind::Image, now, false);
        assert_eq!(feedback.current(now), None);
        feedback.notify(CopyKind::Text, now, true);
        feedback.dismiss();
        assert_eq!(feedback.current(now), None);
        assert_eq!(feedback.delay(now), None);
    }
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

#[cfg(test)]
mod notice_tests {
    use super::*;
    #[test]
    fn notice_pulse_is_finite_and_has_one_short_peak() {
        assert_eq!(notice_pulse(Duration::ZERO), Some(0.0));
        assert!(notice_pulse(Duration::from_millis(120)).unwrap() > 0.9);
        assert!(notice_pulse(Duration::from_millis(400)).unwrap() < 0.5);
        assert_eq!(notice_pulse(Duration::from_millis(650)), None);
        assert_eq!(notice_pulse(Duration::MAX), None);
        for ms in 0..650 {
            assert!((0.0..=1.0).contains(&notice_pulse(Duration::from_millis(ms)).unwrap()));
        }
    }
}
