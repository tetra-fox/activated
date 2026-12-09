//! Placement of the bitmap in the work area.

use super::EDGE_PERCENT;

/// Returns the top-left corner of a bitmap of `size` in a work area of `work`.
///
/// Both are (width, height) in physical pixels. The corner is relative to the
/// work area's own top-left corner. Windows leaves 5% of the free space on the
/// right and below, and truncates toward zero.
pub fn origin(work: (i32, i32), size: (i32, i32)) -> (i32, i32) {
  let along = |work: i32, size: i32| (work - size) * EDGE_PERCENT / 100;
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
}
