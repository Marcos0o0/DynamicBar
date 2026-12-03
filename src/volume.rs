#[derive(Default)]
pub struct Wheel {
    generation: Option<u64>,
    remainder: i32,
}

impl Wheel {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn feed(&mut self, generation: u64, delta: i16) -> i16 {
        let delta = i32::from(delta).clamp(-360, 360);
        if self.generation != Some(generation)
            || delta.signum() != self.remainder.signum() && delta != 0
        {
            self.remainder = 0;
        }
        self.generation = Some(generation);
        self.remainder += delta;
        let steps = self.remainder / 120;
        self.remainder %= 120;
        (steps * 2) as i16
    }
}

/// A bounded clamp transform retains each nudge's saturation while worker requests coalesce.
#[derive(Clone, Copy)]
pub struct VolumeChange {
    offset: i16,
    low: u8,
    high: u8,
}

impl Default for VolumeChange {
    fn default() -> Self {
        Self {
            offset: 0,
            low: 0,
            high: 100,
        }
    }
}

impl VolumeChange {
    pub fn absolute(value: u8) -> Self {
        let value = value.min(100);
        Self {
            offset: 0,
            low: value,
            high: value,
        }
    }

    pub fn nudge(&mut self, delta: i16) {
        self.low = (i32::from(self.low) + i32::from(delta)).clamp(0, 100) as u8;
        self.high = (i32::from(self.high) + i32::from(delta)).clamp(0, 100) as u8;
        self.offset = if self.low == self.high {
            0
        } else {
            self.offset + delta
        };
    }

    pub fn apply(self, current: u8) -> u8 {
        (i32::from(current) + i32::from(self.offset))
            .clamp(i32::from(self.low), i32::from(self.high)) as u8
    }
}
