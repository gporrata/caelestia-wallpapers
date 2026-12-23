use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use anyhow::{Context, Result};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{Rgb, RgbImage};
use std::path::{Path, PathBuf};

use crate::frame;

const FONT: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");

fn render_dir() -> Result<PathBuf> {
    let dir = dirs::cache_dir()
        .context("could not resolve $HOME/.cache")?
        .join("caelestia-wallpapers");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn render_labelled(source: &Path) -> Result<PathBuf> {
    let label = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();

    let opened = image::open(source)
        .with_context(|| format!("failed to open {}", source.display()))?
        .into_rgb8();
    let (target_w, target_h) = frame::output_size(opened.width(), opened.height());
    let mut img = cover_crop(&opened, target_w, target_h);
    draw_label(&mut img, &label)?;

    let dir = render_dir()?;
    for entry in std::fs::read_dir(&dir)?.filter_map(|entry| entry.ok()) {
        if entry.file_name().to_string_lossy().starts_with("current-") {
            let _ = std::fs::remove_file(entry.path());
        }
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let dest = dir.join(format!("current-{stamp}.jpg"));
    let file = std::io::BufWriter::new(std::fs::File::create(&dest)?);
    JpegEncoder::new_with_quality(file, 92).encode_image(&img)?;
    Ok(dest)
}

pub fn cover_crop(source: &RgbImage, target_w: u32, target_h: u32) -> RgbImage {
    let (source_w, source_h) = source.dimensions();
    let scale =
        (target_w as f32 / source_w.max(1) as f32).max(target_h as f32 / source_h.max(1) as f32);
    let resized_w = ((source_w as f32) * scale).ceil() as u32;
    let resized_h = ((source_h as f32) * scale).ceil() as u32;
    let resized = image::imageops::resize(
        source,
        resized_w.max(target_w),
        resized_h.max(target_h),
        FilterType::Triangle,
    );
    let x = resized.width().saturating_sub(target_w) / 2;
    let y = resized.height().saturating_sub(target_h) / 2;
    let crop_w = target_w.min(resized.width() - x);
    let crop_h = target_h.min(resized.height() - y);
    image::imageops::crop_imm(&resized, x, y, crop_w, crop_h).to_image()
}

fn draw_label(img: &mut RgbImage, text: &str) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    let font = FontRef::try_from_slice(FONT).context("failed to load embedded font")?;
    let right = img.width() as f32;
    let bottom = img.height() as f32;
    let size = (bottom * 0.012).clamp(10.0, 48.0);
    let scaled = font.as_scaled(PxScale::from(size));

    let mut width = 0.0f32;
    let mut previous = None;
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        if let Some(previous) = previous {
            width += scaled.kern(previous, id);
        }
        width += scaled.h_advance(id);
        previous = Some(id);
    }

    let pad_x = (size * 0.5).round();
    let pad_y = (size * 0.3).round();
    let margin = (size * 1.2).round();
    let box_w = width.ceil() + pad_x * 2.0;
    let box_h = (scaled.ascent() - scaled.descent()).ceil() + pad_y * 2.0;
    let box_x = (right - margin - box_w).max(0.0);
    let box_y = (bottom - margin - box_h).max(0.0);

    fill_rect(img, box_x, box_y, box_w, box_h, Rgb([0, 0, 0]), 0.35);

    let mut caret = point(box_x + pad_x, box_y + pad_y + scaled.ascent());
    let mut previous = None;
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        if let Some(previous) = previous {
            caret.x += scaled.kern(previous, id);
        }
        let glyph = id.with_scale_and_position(scaled.scale(), caret);
        caret.x += scaled.h_advance(id);
        previous = Some(id);

        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|gx, gy, coverage| {
                let x = bounds.min.x as i64 + gx as i64;
                let y = bounds.min.y as i64 + gy as i64;
                blend(img, x, y, Rgb([255, 255, 255]), coverage * 0.85);
            });
        }
    }
    Ok(())
}

fn fill_rect(img: &mut RgbImage, x: f32, y: f32, w: f32, h: f32, color: Rgb<u8>, alpha: f32) {
    let (x0, y0) = (x.round() as i64, y.round() as i64);
    let (x1, y1) = ((x + w).round() as i64, (y + h).round() as i64);
    for py in y0..y1 {
        for px in x0..x1 {
            blend(img, px, py, color, alpha);
        }
    }
}

fn blend(img: &mut RgbImage, x: i64, y: i64, color: Rgb<u8>, alpha: f32) {
    if x < 0 || y < 0 || x >= img.width() as i64 || y >= img.height() as i64 {
        return;
    }
    let alpha = alpha.clamp(0.0, 1.0);
    let pixel = img.get_pixel_mut(x as u32, y as u32);
    for (dst, src) in pixel.0.iter_mut().zip(color.0) {
        *dst = (*dst as f32 * (1.0 - alpha) + src as f32 * alpha).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cover_crop_fills_a_sixteen_by_nine_frame() {
        let source = RgbImage::from_fn(1000, 2000, |x, y| Rgb([x as u8, y as u8, 40]));
        let cropped = cover_crop(&source, 1920, 1080);
        assert_eq!(cropped.dimensions(), (1920, 1080));
    }

    #[test]
    fn label_changes_the_lower_right_corner() {
        let mut img = RgbImage::from_pixel(1920, 1080, Rgb([200, 200, 200]));
        draw_label(&mut img, "pexels/12345.jpg").unwrap();
        assert_eq!(*img.get_pixel(10, 10), Rgb([200, 200, 200]));
        let changed = (1500..1920)
            .flat_map(|x| (1000..1080).map(move |y| (x, y)))
            .any(|(x, y)| *img.get_pixel(x, y) != Rgb([200, 200, 200]));
        assert!(changed);
    }
}
