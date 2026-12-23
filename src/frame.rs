pub fn meets_frame(
    width: u32,
    height: u32,
    min_width: u32,
    min_height: u32,
    min_aspect: f32,
) -> bool {
    height > 0
        && width >= min_width
        && height >= min_height
        && (width as f32) / (height as f32) >= min_aspect
}

pub fn output_size(width: u32, height: u32) -> (u32, u32) {
    if width >= 3840 && height >= 2160 {
        (3840, 2160)
    } else {
        (1920, 1080)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_accepts_sixteen_by_nine_and_three_by_two() {
        assert!(meets_frame(1920, 1080, 1920, 1080, 1.5));
        assert!(meets_frame(1920, 1280, 1920, 1080, 1.5));
        assert!(!meets_frame(1920, 1440, 1920, 1080, 1.5));
        assert!(!meets_frame(1600, 900, 1920, 1080, 1.5));
        assert!(!meets_frame(1080, 1920, 1920, 1080, 1.5));
    }

    #[test]
    fn output_size_uses_four_k_only_when_the_source_covers_it() {
        assert_eq!(output_size(1920, 1080), (1920, 1080));
        assert_eq!(output_size(4000, 2000), (1920, 1080));
        assert_eq!(output_size(3840, 2160), (3840, 2160));
    }
}
