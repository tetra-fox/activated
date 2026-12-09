//! Placement of the bitmap in the work area.

use super::EDGE_PERCENT;

/// Edges of the work area in physical pixels, measured from the corner of
/// its screen. Windows calls them `rcWork.left`, `.right` and `.bottom`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Work {
  pub left: i32,
  pub right: i32,
  pub bottom: i32,
}

/// Returns the top-left corner of a bitmap of `size` pixels in `work`.
///
/// The corner is measured from the point the edges are measured from, which
/// on Windows is the monitor's corner and not the work area's. Windows leaves
/// 5% of the free space on the right and below. For text that runs right to
/// left (`rtl`) it puts the bitmap 5% of the right edge past the left edge
/// instead. Divisions truncate toward zero.
///
/// # Panics
///
/// Panics if the right or bottom edge or a length is negative.
pub fn origin(work: Work, size: (i32, i32), rtl: bool) -> (i32, i32) {
  let percent = |value: i64, percent: i32| {
    // a share of a sum or difference of two i32 values is within i32
    i32::try_from(value * i64::from(percent) / 100).expect("share of an i32 range fits")
  };
  let along = |edge: i32, size: i32| {
    assert!(edge >= 0 && size >= 0, "lengths are not negative");
    percent(i64::from(edge) - i64::from(size), EDGE_PERCENT)
  };
  let x = if rtl {
    assert!(work.right >= 0, "lengths are not negative");
    percent(i64::from(work.right), 100 - EDGE_PERCENT) + work.left
  } else {
    along(work.right, size.0)
  };
  (x, along(work.bottom, size.1))
}

#[cfg(test)]
mod tests {
  use super::*;

  fn work(right: i32, bottom: i32) -> Work {
    Work {
      left: 0,
      right,
      bottom,
    }
  }

  #[test]
  fn right_to_left_text_sits_five_percent_in_from_the_left() {
    // 1920 * 5 / 100 = 96, and y as for any text
    assert_eq!(origin(work(1920, 1032), (320, 47), true), (96, 935));
    let shifted = Work {
      left: 48,
      ..work(1920, 1032)
    };
    assert_eq!(origin(shifted, (320, 47), true), (144, 935));
  }

  #[test]
  fn leaves_five_percent_of_the_free_space() {
    assert_eq!(origin(work(1920, 1032), (320, 47), false), (1520, 935));
  }

  #[test]
  fn truncates() {
    // (1000 - 333) * 95 / 100 = 633.65
    assert_eq!(origin(work(1000, 1000), (333, 333), false), (633, 633));
  }

  #[test]
  fn truncates_toward_zero_when_the_bitmap_is_larger() {
    // (100 - 111) * 95 / 100 = -10.45
    assert_eq!(origin(work(100, 100), (111, 111), false), (-10, -10));
  }

  #[test]
  fn the_largest_lengths_do_not_overflow() {
    assert_eq!(
      origin(work(i32::MAX, 0), (0, i32::MAX), false),
      (2_040_109_464, -2_040_109_464)
    );
  }
}
