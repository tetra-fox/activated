//! Display scale, and placement of physical pixels on Wayland's logical grid.

/// Denominator of a scale, as `wp_fractional_scale_v1` sends it.
const DENOMINATOR: i32 = 120;

/// A display scale in 120ths: 120 is 100%, 180 is 150%.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale(i32);

impl Scale {
  /// Returns the scale for a numerator in 120ths, or `None` when it is zero or too large.
  pub fn from_120ths(numerator: u32) -> Option<Scale> {
    i32::try_from(numerator)
      .ok()
      .filter(|&numerator| numerator > 0)
      .map(Scale)
  }

  /// Returns the scale for a whole factor, or `None` when it is not positive.
  pub fn from_factor(factor: i32) -> Option<Scale> {
    factor
      .checked_mul(DENOMINATOR)
      .filter(|&numerator| numerator > 0)
      .map(Scale)
  }

  /// The numerator in 120ths.
  pub fn as_120ths(self) -> u32 {
    self.0.unsigned_abs()
  }

  /// Converts a logical length to physical pixels, rounding half up.
  pub fn to_physical(self, logical: i32) -> i32 {
    (logical * self.0 + DENOMINATOR / 2).div_euclid(DENOMINATOR)
  }

  /// Logical distance between neighbouring positions that fall on a whole physical pixel.
  fn step(self) -> i32 {
    DENOMINATOR / gcd(self.0, DENOMINATOR)
  }

  /// Returns the last logical position at or before `physical` that falls on a
  /// whole physical pixel, and that pixel.
  fn snap_down(self, physical: i32) -> (i32, i32) {
    let logical = (physical * DENOMINATOR).div_euclid(self.0);
    let logical = logical - logical.rem_euclid(self.step());
    (logical, logical * self.0 / DENOMINATOR)
  }

  /// Returns the first logical position at or after `physical` that falls on a
  /// whole physical pixel, and that pixel.
  fn snap_up(self, physical: i32) -> (i32, i32) {
    let step = self.step();
    let logical = (physical * DENOMINATOR + self.0 - 1).div_euclid(self.0);
    let logical = logical + (step - logical.rem_euclid(step)) % step;
    (logical, logical * self.0 / DENOMINATOR)
  }
}

fn gcd(a: i32, b: i32) -> i32 {
  if b == 0 { a } else { gcd(b, a % b) }
}

/// Where a surface goes so that an image lands on exact physical pixels.
///
/// Wayland positions and sizes surfaces in whole logical units, which at a
/// fractional scale do not reach every physical pixel. The surface starts on
/// the nearest reachable pixel before the image and the image is inset in the
/// buffer by the difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
  /// Surface position in logical units.
  pub position: (i32, i32),
  /// Surface size in logical units.
  pub size: (i32, i32),
  /// Buffer size in physical pixels.
  pub buffer: (i32, i32),
  /// Position of the image in the buffer, in physical pixels.
  pub inset: (i32, i32),
}

/// Places an image of `size` physical pixels with its corner at `origin` physical pixels.
pub fn place(scale: Scale, origin: (i32, i32), size: (i32, i32)) -> Placement {
  let along = |origin: i32, size: i32| {
    let (position, start) = scale.snap_down(origin);
    let inset = origin - start;
    let (extent, buffer) = scale.snap_up(inset + size);
    (position, extent, buffer, inset)
  };
  let x = along(origin.0, size.0);
  let y = along(origin.1, size.1);
  Placement {
    position: (x.0, y.0),
    size: (x.1, y.1),
    buffer: (x.2, y.2),
    inset: (x.3, y.3),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn scale(numerator: u32) -> Scale {
    Scale::from_120ths(numerator).unwrap()
  }

  #[test]
  fn whole_scales_reach_every_pixel() {
    let placement = place(scale(120), (1001, 7), (100, 47));
    assert_eq!(
      placement,
      Placement {
        position: (1001, 7),
        size: (100, 47),
        buffer: (100, 47),
        inset: (0, 0)
      }
    );
    // at 200% only even pixels are reachable
    let placement = place(scale(240), (1001, 8), (100, 47));
    assert_eq!(
      placement,
      Placement {
        position: (500, 4),
        size: (51, 24),
        buffer: (102, 48),
        inset: (1, 0)
      }
    );
  }

  #[test]
  fn at_150_percent_surfaces_move_in_steps_of_three_pixels() {
    let placement = place(scale(180), (1001, 999), (100, 3));
    // 999 is logical 666, so x is inset by 2 and 102 pixels are logical 68
    assert_eq!(
      placement,
      Placement {
        position: (666, 666),
        size: (68, 2),
        buffer: (102, 3),
        inset: (2, 0)
      }
    );
  }

  #[test]
  fn at_125_percent_surfaces_move_in_steps_of_five_pixels() {
    let placement = place(scale(150), (13, 0), (10, 5));
    assert_eq!(
      placement,
      Placement {
        position: (8, 0),
        size: (12, 4),
        buffer: (15, 5),
        inset: (3, 0)
      }
    );
  }

  #[test]
  fn negative_origins_snap_toward_the_start() {
    // -4 is not reachable, -6 is logical -4. 2 + 6 pixels round up to 9, logical 6
    let placement = place(scale(180), (-4, 0), (6, 3));
    assert_eq!(
      placement,
      Placement {
        position: (-4, 0),
        size: (6, 2),
        buffer: (9, 3),
        inset: (2, 0)
      }
    );
  }

  #[test]
  fn logical_lengths_round_to_physical() {
    assert_eq!(scale(180).to_physical(2560), 3840);
    // 1.25 * 2 = 2.5
    assert_eq!(scale(150).to_physical(2), 3);
  }

  #[test]
  fn rejects_a_zero_scale() {
    assert_eq!(Scale::from_120ths(0), None);
    assert_eq!(Scale::from_factor(0), None);
  }
}
