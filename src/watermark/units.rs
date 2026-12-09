//! Windows unit conversions.

/// DPI at a scale of 100%.
const BASE_DPI: i32 = 96;

/// Points per inch.
const POINTS_PER_INCH: i32 = 72;

/// Returns `a * b / c` rounded to nearest, as `MulDiv` does.
///
/// Halves round away from zero.
///
/// # Panics
///
/// Panics if `c` is zero or the result does not fit in an `i32`.
pub fn mul_div(a: i32, b: i32, c: i32) -> i32 {
  let (product, c) = (i64::from(a) * i64::from(b), i64::from(c));
  let magnitude = (product.abs() + c.abs() / 2) / c.abs();
  let quotient = if (product < 0) == (c < 0) {
    magnitude
  } else {
    -magnitude
  };
  i32::try_from(quotient).expect("result fits in i32")
}

/// A display scale in 120ths: 120 is 100%, 180 is 150%.
///
/// Always positive and no larger than `i32::MAX`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale(i32);

impl Scale {
  /// Denominator of a scale.
  pub const DENOMINATOR: i32 = 120;

  /// A scale of 100%.
  pub const ONE: Scale = Scale(Scale::DENOMINATOR);

  /// Returns the scale for a numerator in 120ths, or `None` when it is zero
  /// or larger than `i32::MAX`.
  pub fn from_120ths(numerator: u32) -> Option<Scale> {
    i32::try_from(numerator)
      .ok()
      .filter(|&numerator| numerator > 0)
      .map(Scale)
  }

  /// Returns the scale for a factor, 1.5 for 150%, rounded to the nearest
  /// 120th. `None` when the result would be out of range.
  pub fn from_factor(factor: f64) -> Option<Scale> {
    // the cast saturates and turns NaN into 0, so every value out of range
    // stays out of range for from_120ths
    Scale::from_120ths((factor * f64::from(Scale::DENOMINATOR)).round() as u32)
  }

  /// The numerator in 120ths.
  pub fn as_120ths(self) -> i32 {
    self.0
  }
}

/// Returns the DPI Windows reports at `scale`.
///
/// Windows reports no less than 96, so scales below 100% count as 100%.
pub fn dpi(scale: Scale) -> i32 {
  mul_div(BASE_DPI, scale.as_120ths(), Scale::DENOMINATOR).max(BASE_DPI)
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
    // a half rounds away from zero
    assert_eq!(mul_div(1, 1, 2), 1);
    assert_eq!(mul_div(-1, 1, 2), -1);
  }

  #[test]
  fn negative_values_round_to_nearest() {
    // a mark shifted 60 units at 20 px and 2048 units per em is -0.59 px
    assert_eq!(mul_div(-60, 20, 2048), -1);
    assert_eq!(mul_div(-12, 1, 10), -1);
    assert_eq!(mul_div(12, -1, 10), -1);
    assert_eq!(mul_div(-12, -1, 10), 1);
  }

  fn scale(numerator: u32) -> Scale {
    Scale::from_120ths(numerator).unwrap()
  }

  #[test]
  fn dpi_follows_scale() {
    assert_eq!(dpi(scale(120)), 96);
    assert_eq!(dpi(scale(150)), 120);
    assert_eq!(dpi(scale(180)), 144);
    assert_eq!(dpi(scale(240)), 192);
    // 75% would be 72
    assert_eq!(dpi(scale(90)), 96);
  }

  #[test]
  fn a_scale_is_positive_and_fits_what_dpi_takes() {
    assert_eq!(Scale::from_120ths(0), None);
    assert_eq!(Scale::from_120ths(1 << 31), None);
    assert_eq!(dpi(scale(i32::MAX.unsigned_abs())), 1_717_986_918);
    assert_eq!(Scale::from_factor(0.0), None);
    assert_eq!(Scale::from_factor(-1.0), None);
    assert_eq!(Scale::from_factor(f64::NAN), None);
    assert_eq!(Scale::from_factor(f64::INFINITY), None);
    assert_eq!(Scale::from_factor(1.0), Some(Scale::ONE));
    assert_eq!(Scale::from_factor(1.5), Some(scale(180)));
  }
}
