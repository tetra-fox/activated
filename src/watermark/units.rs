//! Windows unit conversions.

/// DPI at a scale of 100%.
const BASE_DPI: i32 = 96;

/// Points per inch.
const POINTS_PER_INCH: i32 = 72;

/// Returns `a * b / c` rounded to nearest, as `MulDiv` does for positive values.
///
/// # Panics
///
/// Panics if `c` is zero or the result does not fit in an `i32`.
pub fn mul_div(a: i32, b: i32, c: i32) -> i32 {
  let (a, b, c) = (i64::from(a), i64::from(b), i64::from(c));
  i32::try_from((a * b + c / 2) / c).expect("result fits in i32")
}

/// Returns the DPI Windows reports at a display scale given in 120ths.
///
/// Windows reports no less than 96, so scales below 100% count as 100%.
pub fn dpi(scale_120: u32) -> i32 {
  let scale = i32::try_from(scale_120).expect("scale fits in i32");
  mul_div(BASE_DPI, scale, 120).max(BASE_DPI)
}

/// Returns the em height in pixels of a font of `points` at `dpi`.
pub fn pixel_height(points: i32, dpi: i32) -> i32 {
  mul_div(points, dpi, POINTS_PER_INCH)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn rounds_to_nearest() {
    // 11 pt at 96 DPI is 14.67 px
    assert_eq!(pixel_height(11, 96), 15);
    assert_eq!(pixel_height(15, 96), 20);
    // 11 pt at 120 DPI is 18.33 px
    assert_eq!(pixel_height(11, 120), 18);
    // a half rounds up
    assert_eq!(mul_div(1, 1, 2), 1);
  }

  #[test]
  fn dpi_follows_scale() {
    assert_eq!(dpi(120), 96);
    assert_eq!(dpi(150), 120);
    assert_eq!(dpi(180), 144);
    assert_eq!(dpi(240), 192);
    // 75% would be 72
    assert_eq!(dpi(90), 96);
  }
}
