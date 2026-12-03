/// Composite an opaque captured panel into the premultiplied silhouette.
pub fn composite(
    destination: &mut [u8],
    size: (usize, usize),
    stride: usize,
    source: &[u8],
    source_size: (usize, usize),
    offset: (i32, i32),
    opacity: u8,
) {
    if opacity == 0 {
        return;
    }
    let (width, height) = size;
    let (source_width, source_height) = source_size;
    assert!(width <= stride && destination.len() >= stride * height * 4);
    assert!(source.len() >= source_width * source_height * 4);
    let left = offset.0.max(0) as usize;
    let top = offset.1.max(0) as usize;
    let right = (offset.0 as i64 + source_width as i64).clamp(0, width as i64) as usize;
    let bottom = (offset.1 as i64 + source_height as i64).clamp(0, height as i64) as usize;
    let opacity = u32::from(opacity);
    for y in top..bottom {
        let source_y = (y as i64 - i64::from(offset.1)) as usize;
        for x in left..right {
            let source_x = (x as i64 - i64::from(offset.0)) as usize;
            let pixel = &mut destination[(y * stride + x) * 4..][..4];
            let alpha = u32::from(pixel[3]);
            if alpha == 0 {
                continue;
            }
            let captured = &source[(source_y * source_width + source_x) * 4..][..4];
            for channel in 0..3 {
                pixel[channel] = ((u32::from(captured[channel]) * alpha * opacity
                    + u32::from(pixel[channel]) * (255 - opacity) * 255
                    + 32512)
                    / 65025) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::composite;
    #[test]
    fn snapshot_keeps_the_mask_and_the_physical_buffer_stride() {
        let mut output = vec![0; 4 * 3 * 4];
        output[0..4].copy_from_slice(&[10, 20, 30, 128]);
        output[4..8].copy_from_slice(&[15, 25, 35, 255]);
        output[16..20].copy_from_slice(&[5, 15, 25, 255]);
        output[20..24].copy_from_slice(&[9, 19, 29, 0]);
        let padding = output[8..16].to_vec();
        let source = [100, 150, 200, 255].repeat(4);
        composite(&mut output, (2, 2), 4, &source, (2, 2), (0, 0), 255);
        assert_eq!(&output[0..4], &[50, 75, 100, 128]);
        assert_eq!(&output[4..8], &[100, 150, 200, 255]);
        assert_eq!(&output[16..20], &[100, 150, 200, 255]);
        assert_eq!(&output[20..24], &[9, 19, 29, 0]);
        assert_eq!(&output[8..16], padding);
    }
    #[test]
    fn half_reveal_preserves_premultiplication() {
        let mut output = [10, 20, 30, 128];
        composite(
            &mut output,
            (1, 1),
            1,
            &[100, 150, 200, 255],
            (1, 1),
            (0, 0),
            128,
        );
        assert_eq!(output, [30, 48, 65, 128]);
    }
    #[test]
    fn translated_reveal_crops_without_wrapping_or_touching_the_background() {
        let mut output = [10, 20, 30, 255].repeat(6);
        let source = [100, 110, 120, 255, 200, 210, 220, 255];
        let original = output.clone();
        composite(&mut output, (3, 2), 3, &source, (2, 1), (-1, 1), 0);
        assert_eq!(output, original);
        composite(&mut output, (3, 2), 3, &source, (2, 1), (-1, 1), 255);
        assert_eq!(&output[12..16], &[200, 210, 220, 255]);
        assert_eq!(&output[0..12], &original[0..12]);
        assert_eq!(&output[16..24], &original[16..24]);
    }
}
