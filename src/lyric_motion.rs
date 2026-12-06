use std::time::{Duration, Instant};

pub fn compact_offset(seconds: f32, overflow: f32) -> f32 {
    ((seconds - 1.5).max(0.0) * 24.0).min(overflow.max(0.0))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub track: u64,
    pub line: Option<usize>,
    pub current: bool,
}

#[derive(Default)]
pub struct Motion {
    key: Option<Key>,
    started: Option<Instant>,
}
impl Motion {
    pub fn retarget(&mut self, key: Key, animate: bool, now: Instant) {
        if !animate {
            self.started = None;
        }
        if self.key == Some(key) {
            return;
        }
        self.started = self
            .key
            .filter(|old| {
                animate
                    && old.track == key.track
                    && old.current
                    && key.current
                    && old.line.and_then(|i| i.checked_add(1)) == key.line
            })
            .map(|_| now);
        self.key = Some(key);
    }
    pub fn progress(&self, now: Instant) -> f32 {
        let Some(started) = self.started else {
            return 1.0;
        };
        let t = (now.saturating_duration_since(started).as_secs_f32() / 0.220).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
    pub fn active(&self, now: Instant) -> bool {
        self.started.is_some_and(|started| {
            now.saturating_duration_since(started) < Duration::from_millis(220)
        })
    }
    pub fn stop(&mut self) {
        self.started = None;
    }
}
