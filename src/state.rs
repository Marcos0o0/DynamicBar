#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub fn placement(work: Bounds, width: i32, height: i32, inset: i32) -> Bounds {
    let width = width.clamp(1, work.width.max(1));
    let height = height.clamp(1, work.height.max(1));
    Bounds {
        x: work.x + (work.width - width).max(0) / 2,
        y: work.y + inset.clamp(0, (work.height - height).max(0)),
        width,
        height,
    }
}

#[derive(Default)]
pub struct Motion {
    pub progress: f32,
    velocity: f32,
}

impl Motion {
    pub fn snap(&mut self, target: f32) {
        self.progress = if target.is_finite() {
            target.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.velocity = 0.0;
    }
    pub fn update(&mut self, target: f32, elapsed_ms: f32) -> bool {
        if !target.is_finite() {
            return false;
        }
        let target = target.clamp(0.0, 1.0);
        if elapsed_ms.is_finite() && elapsed_ms > 0.0 {
            // Exact critically damped solution: preserves velocity and does not depend on frame rate.
            let omega = std::f64::consts::TAU / 0.30;
            let elapsed = elapsed_ms as f64 / 1000.0;
            let displacement = (self.progress - target) as f64;
            let coefficient = self.velocity as f64 + omega * displacement;
            let decay = (-omega * elapsed).exp();
            self.progress = (target as f64 + (displacement + coefficient * elapsed) * decay) as f32;
            self.velocity = ((self.velocity as f64 - omega * coefficient * elapsed) * decay) as f32;
        }
        let visible_error = (shaped_progress(self.progress) - shaped_progress(target)).abs();
        let p = self.progress.clamp(0.0, 1.0);
        let visible_speed = (6.0 * p * (1.0 - p) * self.velocity).abs();
        if visible_error < 0.001 && visible_speed < 0.025 {
            self.snap(target);
            false
        } else {
            true
        }
    }

    pub fn size(&self, media: bool) -> (f32, f32) {
        self.size_for(media, crate::preferences::CompactSize::Medium)
    }
    pub fn size_for(&self, media: bool, size: crate::preferences::CompactSize) -> (f32, f32) {
        let progress = shaped_progress(self.progress);
        let compact_width = size.width(media) as f32;
        let expanded = size.expanded();
        (
            compact_width + (expanded.0 as f32 - compact_width) * progress,
            40.0 + (expanded.1 as f32 - 40.0) * progress,
        )
    }
}

fn shaped_progress(progress: f32) -> f32 {
    let p = progress.clamp(0.0, 1.0);
    p * p * (3.0 - 2.0 * p)
}

#[derive(Default)]
pub struct CompactResize {
    current: Option<(f32, f32)>,
    target: (f32, f32),
    velocity: (f32, f32),
}
impl CompactResize {
    pub fn current(&self) -> (f32, f32) {
        self.current.unwrap_or(self.target)
    }
    pub fn active(&self) -> bool {
        self.current.is_some_and(|value| value != self.target)
    }
    pub fn retarget(&mut self, target: (f32, f32), animate: bool) {
        if !target.0.is_finite() || !target.1.is_finite() || target.0 <= 0.0 || target.1 <= 0.0 {
            return;
        }
        self.target = target;
        if self.current.is_none() || !animate {
            self.current = Some(target);
            self.velocity = (0.0, 0.0);
        }
    }
    pub fn advance(&mut self, elapsed_ms: f32) -> bool {
        if !self.active() {
            return false;
        }
        if !elapsed_ms.is_finite() || elapsed_ms <= 0.0 {
            return true;
        }
        let mut value = self.current();
        let omega = std::f64::consts::TAU / 0.24;
        let elapsed = f64::from(elapsed_ms) / 1000.0;
        let step = |value: f32, target: f32, velocity: f32| {
            let displacement = f64::from(value - target);
            let coefficient = f64::from(velocity) + omega * displacement;
            let decay = (-omega * elapsed).exp();
            (
                (f64::from(target) + (displacement + coefficient * elapsed) * decay) as f32,
                ((f64::from(velocity) - omega * coefficient * elapsed) * decay) as f32,
            )
        };
        (value.0, self.velocity.0) = step(value.0, self.target.0, self.velocity.0);
        (value.1, self.velocity.1) = step(value.1, self.target.1, self.velocity.1);
        if (value.0 - self.target.0).abs() < 0.15
            && (value.1 - self.target.1).abs() < 0.15
            && self.velocity.0.abs() < 2.0
            && self.velocity.1.abs() < 2.0
        {
            value = self.target;
            self.velocity = (0.0, 0.0);
        }
        self.current = Some(value);
        self.active()
    }
}

pub fn playback_bounds(start: i64, end: i64, position: i64) -> Option<(u64, u64)> {
    (end > start).then(|| {
        (
            position.clamp(start, end).abs_diff(start),
            end.abs_diff(start),
        )
    })
}
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct VolumeGesture(Option<u64>);

impl VolumeGesture {
    pub fn begin(&mut self, generation: u64) {
        self.0 = Some(generation);
    }

    pub fn end(&mut self) {
        self.0 = None;
    }

    pub fn for_endpoint(&self, current: u64) -> Option<u64> {
        (self.0.is_none_or(|generation| generation == current)).then_some(current)
    }
}

pub struct ManagerRetry {
    deadline: Option<Instant>,
    delay_seconds: u64,
}

impl Default for ManagerRetry {
    fn default() -> Self {
        Self::new(Instant::now())
    }
}

impl ManagerRetry {
    pub fn new(now: Instant) -> Self {
        Self {
            deadline: Some(now),
            delay_seconds: 1,
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    pub fn start_if_due(&mut self, now: Instant) -> bool {
        if self.deadline.is_some_and(|deadline| deadline <= now) {
            self.deadline = None;
            return true;
        }
        false
    }

    pub fn failed(&mut self, now: Instant) {
        self.deadline = Some(now + Duration::from_secs(self.delay_seconds));
        self.delay_seconds = (self.delay_seconds * 2).min(30);
    }
}

pub fn bounded_media_text(text: &[u16]) -> String {
    const LIMIT: usize = 512;
    let mut end = text.len().min(LIMIT);
    if text.len() > LIMIT
        && (0xd800..=0xdbff).contains(&text[LIMIT - 1])
        && (0xdc00..=0xdfff).contains(&text[LIMIT])
    {
        end -= 1;
    }
    String::from_utf16_lossy(&text[..end])
}
