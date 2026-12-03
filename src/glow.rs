use std::f32::consts::{PI, TAU};

pub fn column(position: f32, seconds: f32) -> (f32, f32) {
    if !(0.0..1.0).contains(&position) {
        return (0.0, 0.0);
    }
    let edge = (PI * position).sin().powf(0.8);
    let wave = ((position * 1.5 - seconds / 8.0) * TAU)
        .sin()
        .mul_add(0.5, 0.5);
    (edge, wave)
}

pub fn vertical(y: f32) -> (f32, f32) {
    let smooth = |value: f32| {
        let t = value.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let fade = smooth(y / 8.0) * smooth((56.0 - y) / 18.0);
    (
        (-0.5 * ((y - 10.0) / 11.0).powi(2)).exp() * fade,
        (-0.5 * ((y - 22.0) / 13.0).powi(2)).exp() * fade,
    )
}

pub fn blend((edge, wave): (f32, f32), (near, far): (f32, f32)) -> f32 {
    edge * 0.22 * ((1.0 - wave) * near + wave * far)
}

#[derive(Default)]
pub struct Motion {
    seconds: f32,
}
impl Motion {
    pub fn seconds(&self) -> f32 {
        self.seconds
    }
    pub fn advance(&mut self, elapsed: f32, playing: bool, reduced: bool) -> bool {
        if !playing || reduced || !elapsed.is_finite() || elapsed <= 0.0 {
            return false;
        }
        self.seconds = (self.seconds + elapsed.min(0.2)) % 8.0;
        true
    }
}
