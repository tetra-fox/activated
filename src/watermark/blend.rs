//! The bitmap and the pixel math that turns ClearType text into gray with alpha.

use super::{GRAY, OPACITY};

/// Bytes per pixel of a [`Bitmap`].
pub const BYTES_PER_PIXEL: usize = 4;

/// Bytes per pixel of the black-on-white text a row is blended from.
pub const RGB_BYTES_PER_PIXEL: usize = 3;

/// The watermark image: premultiplied B, G, R, A bytes, rows top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
  width: usize,
  height: usize,
  data: Vec<u8>,
}

impl Bitmap {
  /// Returns a fully transparent bitmap.
  pub fn new(width: usize, height: usize) -> Bitmap {
    Bitmap {
      width,
      height,
      data: vec![0; width * height * BYTES_PER_PIXEL],
    }
  }

  /// Width in pixels.
  pub fn width(&self) -> usize {
    self.width
  }

  /// Height in pixels.
  pub fn height(&self) -> usize {
    self.height
  }

  /// The pixel bytes, `width * 4` per row.
  pub fn data(&self) -> &[u8] {
    &self.data
  }

  /// Blends black-on-white text into the bitmap in the watermark's gray.
  ///
  /// `rgb` holds rows of `width` pixels of 3 bytes each. Its top-left pixel
  /// lands on (`left`, `top`). The parts outside the bitmap are skipped, and a
  /// bitmap without width takes nothing.
  ///
  /// # Panics
  ///
  /// Panics if `width` is zero or `rgb` is not a whole number of rows.
  pub fn blend_text(&mut self, left: usize, top: usize, rgb: &[u8], width: usize) {
    let stride = width * RGB_BYTES_PER_PIXEL;
    assert_eq!(rgb.len() % stride, 0, "whole rows");
    if self.width == 0 {
      return;
    }
    let dst_stride = self.width * BYTES_PER_PIXEL;
    let dst_rows = self.data.chunks_exact_mut(dst_stride).skip(top);
    for (src_row, dst_row) in rgb.chunks_exact(stride).zip(dst_rows) {
      let (src, _) = src_row.as_chunks::<RGB_BYTES_PER_PIXEL>();
      let (dst, _) = dst_row.as_chunks_mut::<BYTES_PER_PIXEL>();
      for (&[red, green, blue], dst) in src.iter().zip(dst.iter_mut().skip(left)) {
        blend_pixel(dst, coverage(red, green, blue));
      }
    }
  }

  /// Multiplies every channel by the watermark's constant opacity.
  pub fn apply_opacity(&mut self) {
    for byte in &mut self.data {
      *byte = scale(*byte, OPACITY);
    }
  }
}

/// Returns how much of a pixel the text covers, from its black-on-white color.
///
/// The three subpixels weigh 1:2:1, as in Windows.
fn coverage(red: u8, green: u8, blue: u8) -> u8 {
  let sum = u32::from(blue) + 2 * u32::from(green) + u32::from(red);
  // 255 * 4 >> 2 is 255, so the shifted sum always fits
  !u8::try_from(sum >> 2).expect("weighted mean fits in u8")
}

/// Blends the watermark gray over one premultiplied pixel at `coverage`.
fn blend_pixel(pixel: &mut [u8; BYTES_PER_PIXEL], coverage: u8) {
  if coverage == 0 {
    return;
  }
  for (channel, target) in pixel.iter_mut().zip([GRAY, GRAY, GRAY, u8::MAX]) {
    let step = (i32::from(target) - i32::from(*channel)) * i32::from(coverage) / 255;
    *channel = u8::try_from(i32::from(*channel) + step).expect("blend stays between its ends");
  }
}

/// Returns `value * factor / 255`, truncated.
fn scale(value: u8, factor: u8) -> u8 {
  u8::try_from(u32::from(value) * u32::from(factor) / 255).expect("product of fractions fits")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn white_is_no_coverage_and_black_is_full() {
    assert_eq!(coverage(255, 255, 255), 0);
    assert_eq!(coverage(0, 0, 0), 255);
  }

  #[test]
  fn green_weighs_double() {
    // (0 + 2 * 0 + 255) >> 2 = 63, (255 + 2 * 0 + 255) >> 2 = 127
    assert_eq!(coverage(255, 0, 0), 255 - 63);
    assert_eq!(coverage(255, 0, 255), 255 - 127);
    assert_eq!(coverage(0, 255, 0), 255 - 127);
  }

  #[test]
  fn text_on_transparent_is_premultiplied_gray() {
    let mut bitmap = Bitmap::new(2, 1);
    // black pixel, then a half-covered one: (128 * 4) >> 2 = 128, coverage 127
    bitmap.blend_text(0, 0, &[0, 0, 0, 128, 128, 128], 2);
    // 168 * 127 / 255 = 83.67
    assert_eq!(bitmap.data(), [168, 168, 168, 255, 83, 83, 83, 127]);
  }

  #[test]
  fn opacity_scales_every_channel() {
    let mut bitmap = Bitmap::new(1, 1);
    bitmap.blend_text(0, 0, &[0, 0, 0], 1);
    bitmap.apply_opacity();
    // 168 * 192 / 255 = 126.49, 255 * 192 / 255 = 192
    assert_eq!(bitmap.data(), [126, 126, 126, 192]);
  }

  #[test]
  fn a_bitmap_without_width_takes_no_text() {
    let mut bitmap = Bitmap::new(0, 1);
    bitmap.blend_text(0, 0, &[0; 3], 1);
    assert!(bitmap.data().is_empty());
  }

  #[test]
  fn text_lands_at_its_offset_and_clips() {
    let mut bitmap = Bitmap::new(2, 2);
    // a 2x1 black strip at (1, 1): only its first pixel is inside
    bitmap.blend_text(1, 1, &[0; 6], 2);
    let (pixels, _) = bitmap.data().as_chunks::<BYTES_PER_PIXEL>();
    let alpha: Vec<u8> = pixels.iter().map(|pixel| pixel[3]).collect();
    assert_eq!(alpha, [0, 0, 0, 255]);
  }
}
