pub const BASE: u32 = 0x0c0c0e;

/// The top shoulders meet the display edge; the lower segment stays straight.
pub fn bar_outline(width: f32, height: f32) -> Vec<(f32, f32)> {
    bar_outline_rounded(width, height, 0)
}
pub fn bar_outline_rounded(width: f32, height: f32, rounding: u8) -> Vec<(f32, f32)> {
    let inset = 20.0_f32.min(width * 0.2);
    let shoulder = 24.0_f32.min(height * 0.45);
    let radius = match rounding {
        1 => 0.0,
        2 => 32.0_f32.min(height * 0.4),
        3 => 44.0_f32.min(height * 0.5),
        _ => 20.0_f32.min(height * 0.25).min(width * 0.1),
    }
    .min(((width - 2.0 * inset) / 2.0).max(0.0));
    let mut points = vec![(0.0, 0.0), (width, 0.0)];
    curve(
        &mut points,
        (width, 0.0),
        (width - inset * 0.65, 0.0),
        (width - inset, shoulder * 0.35),
        (width - inset, shoulder),
    );
    points.push((width - inset, height - radius));
    curve(
        &mut points,
        (width - inset, height - radius),
        (width - inset, height),
        (width - inset, height),
        (width - inset - radius, height),
    );
    points.push((inset + radius, height));
    curve(
        &mut points,
        (inset + radius, height),
        (inset, height),
        (inset, height),
        (inset, height - radius),
    );
    points.push((inset, shoulder));
    curve(
        &mut points,
        (inset, shoulder),
        (inset, shoulder * 0.35),
        (inset * 0.65, 0.0),
        (0.0, 0.0),
    );
    points
}

fn curve(points: &mut Vec<(f32, f32)>, a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) {
    for step in 1..=16 {
        let t = step as f32 / 16.0;
        let u = 1.0 - t;
        points.push((
            u * u * u * a.0 + 3.0 * u * u * t * b.0 + 3.0 * u * t * t * c.0 + t * t * t * d.0,
            u * u * u * a.1 + 3.0 * u * u * t * b.1 + 3.0 * u * t * t * c.1 + t * t * t * d.1,
        ));
    }
}

/// WIC produces premultiplied BGRA. Sample at most 64 pixels, only on art change.
pub fn cover_tint(pixels: &[u8]) -> u32 {
    let mut sum = [0_u64; 3];
    let mut alpha = 0_u64;
    for pixel in pixels
        .chunks_exact(4)
        .step_by((pixels.len() / 4 / 64).max(1))
        .take(64)
    {
        for channel in 0..3 {
            sum[channel] += u64::from(pixel[2 - channel]);
        }
        alpha += u64::from(pixel[3]);
    }
    if alpha == 0 {
        return BASE;
    }
    let mut result = 0;
    for (index, value) in sum.iter().enumerate() {
        let shift = 16 - index * 8;
        let base = (BASE >> shift) & 255;
        let average = (value * 255 / alpha).min(255) as u32;
        result |= ((base * 88 + average * 12) / 100) << shift;
    }
    result
}

/// Cached on artwork changes; the displayed center crop has premultiplied rounded corners.
pub fn rounded_art(width: u32, height: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    let length = usize::try_from(
        u64::from(width)
            .checked_mul(u64::from(height))?
            .checked_mul(4)?,
    )
    .ok()?;
    if width == 0 || height == 0 || length != pixels.len() {
        return None;
    }
    let mut result = pixels.to_vec();
    let side = width.min(height);
    let left = (width - side) / 2;
    let top = (height - side) / 2;
    // At least three source pixels keep the outer corner outside the AA fringe.
    let radius = (side as f32 / 6.0).max(3.0).min(side as f32 / 2.0);
    for y in 0..side {
        for x in 0..side {
            let dx = (radius - x as f32 - 0.5)
                .max(x as f32 + 0.5 - (side as f32 - radius))
                .max(0.0);
            let dy = (radius - y as f32 - 0.5)
                .max(y as f32 + 0.5 - (side as f32 - radius))
                .max(0.0);
            let coverage = (radius + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
            let offset =
                ((u64::from(y + top) * u64::from(width) + u64::from(x + left)) * 4) as usize;
            for channel in &mut result[offset..offset + 4] {
                *channel = (*channel as f32 * coverage).round() as u8;
            }
        }
    }
    Some(result)
}

/// A bounded sample favors chromatic artwork details over neutral backgrounds.
pub fn cover_accent(pixels: &[u8]) -> u32 {
    let mut best = (0u32, BASE);
    let count = pixels.len() / 4;
    let samples = count.min(64);
    for sample in 0..samples {
        let index = if samples == 1 {
            0
        } else {
            (sample as u128 * (count - 1) as u128 / (samples - 1) as u128) as usize
        };
        let pixel = &pixels[index * 4..index * 4 + 4];
        let alpha = u32::from(pixel[3]);
        if alpha < 32 {
            continue;
        }
        let rgb = [pixel[2], pixel[1], pixel[0]].map(|c| (u32::from(c) * 255 / alpha).min(255));
        let max = *rgb.iter().max().unwrap();
        let min = *rgb.iter().min().unwrap();
        let score = (max - min) * 2 + max / 4;
        if score > best.0 {
            best = (score, (rgb[0] << 16) | (rgb[1] << 8) | rgb[2]);
        }
    }
    best.1
}

/// Frame local app logos by their visible alpha, keeping a small breathing margin.
pub fn notification_icon(width: u32, height: u32, pixels: &[u8]) -> Option<(u32, Vec<u8>)> {
    if width == 0
        || height == 0
        || width.max(height) > 512
        || pixels.len() != (u64::from(width) * u64::from(height) * 4) as usize
    {
        return None;
    }
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
    for y in 0..height {
        for x in 0..width {
            if pixels[((y * width + x) * 4 + 3) as usize] >= 8 {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
    }
    if right <= left || bottom <= top {
        return None;
    }
    let (w, h) = (right - left, bottom - top);
    let side = w.max(h) + 2 * w.max(h).div_ceil(10);
    let (dx, dy) = ((side - w) / 2, (side - h) / 2);
    let mut framed = vec![0; (side * side * 4) as usize];
    for y in 0..h {
        let from = (((top + y) * width + left) * 4) as usize;
        let to = (((dy + y) * side + dx) * 4) as usize;
        framed[to..to + w as usize * 4].copy_from_slice(&pixels[from..from + w as usize * 4]);
    }
    Some((side, framed))
}
