//! Placement of the bitmap in the work area.

use super::EDGE_PERCENT;

/// Returns the top-left corner of a bitmap of `size` in a work area that ends at `work`.
///
/// `work` is the right and the bottom edge of the work area, `size` the width
/// and height of the bitmap, all in physical pixels. The corner is measured
/// from the point the edges are measured from, which on Windows is the
/// monitor's corner and not the work area's. Windows leaves 5% of the free
/// space on the right and below, and truncates toward zero.
///
/// # Panics
///
/// Panics if a length is negative.
pub fn origin(work: (i32, i32), size: (i32, i32)) -> (i32, i32) {
  let along = |work: i32, size: i32| {
    assert!(work >= 0 && size >= 0, "lengths are not negative");
    let free = i64::from(work) - i64::from(size);
    // 95% of a difference of two i32 lengths is within i32
    i32::try_from(free * i64::from(EDGE_PERCENT) / 100).expect("share of the free space fits")
  };
  (along(work.0, size.0), along(work.1, size.1))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn leaves_five_percent_of_the_free_space() {
    assert_eq!(origin((1920, 1032), (320, 47)), (1520, 935));
  }

  #[test]
  fn truncates() {
    // (1000 - 333) * 95 / 100 = 633.65
    assert_eq!(origin((1000, 1000), (333, 333)), (633, 633));
  }

  #[test]
  fn truncates_toward_zero_when_the_bitmap_is_larger() {
    // (100 - 111) * 95 / 100 = -10.45
    assert_eq!(origin((100, 100), (111, 111)), (-10, -10));
  }

  #[test]
  fn the_largest_lengths_do_not_overflow() {
    assert_eq!(
      origin((i32::MAX, 0), (0, i32::MAX)),
      (2_040_109_464, -2_040_109_464)
    );
  }
}
