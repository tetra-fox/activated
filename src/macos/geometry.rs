//! Conversions between AppKit's screen coordinates and the watermark's pixels.
//!
//! AppKit measures in points from the bottom-left corner of the primary screen
//! with y up. The watermark is placed in physical pixels from the top-left
//! corner of its own screen with y down, as on Windows.

use anyhow::{Result, ensure};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use crate::render::Target;
use crate::watermark::position::Work;

/// A screen as AppKit describes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
  /// The whole screen, in points.
  pub frame: NSRect,
  /// The part the menu bar and the Dock leave free, in points.
  pub visible: NSRect,
  /// Physical pixels per point.
  pub factor: f64,
}

/// Where the watermark goes on a screen, in points with y up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
  /// Frame of the window, the whole points around the image.
  pub window: NSRect,
  /// Frame of the image, from the window's bottom-left corner.
  pub image: NSRect,
}

impl Screen {
  /// Returns the screen in the terms the watermark is fitted to.
  ///
  /// # Errors
  ///
  /// Fails when the scale is not a positive number that fits, or a length in
  /// pixels does not fit in an `i32`.
  pub fn target(&self) -> Result<Target> {
    Ok(Target {
      scale_120: self.scale_120()?,
      width: self.width()?,
      work: self.work_edges()?,
    })
  }

  /// Scale of the screen in 120ths, the unit Windows DPI is derived from.
  fn scale_120(&self) -> Result<u32> {
    let scale = (self.factor * 120.0).round();
    ensure!(
      scale >= 1.0 && scale <= f64::from(i32::MAX),
      "screen has a scale factor of {}",
      self.factor
    );
    // checked above to be a whole number in range
    Ok(scale as u32)
  }

  /// Width of the screen in physical pixels.
  fn width(&self) -> Result<i32> {
    self.pixels(self.frame.size.width)
  }

  /// Edges of the work area in physical pixels, measured from the screen's
  /// top-left corner.
  fn work_edges(&self) -> Result<Work> {
    let (frame, visible) = (self.frame, self.visible);
    let left = visible.origin.x - frame.origin.x;
    let right = left + visible.size.width;
    // y is up, so the lower edge of the work area is its origin
    let bottom = frame.origin.y + frame.size.height - visible.origin.y;
    Ok(Work {
      left: self.pixels(left)?,
      right: self.pixels(right)?,
      bottom: self.pixels(bottom)?,
    })
  }

  /// Returns where a bitmap of `size` pixels goes when its top-left corner is
  /// `origin` pixels from the screen's top-left corner.
  pub fn place(&self, origin: (i32, i32), size: (i32, i32)) -> Placement {
    let points = |pixels: i32| f64::from(pixels) / self.factor;
    let frame = self.frame;
    let (width, height) = (points(size.0), points(size.1));
    let left = frame.origin.x + points(origin.0);
    let bottom = frame.origin.y + frame.size.height - points(origin.1) - height;
    // a window's frame is in whole points, which an odd pixel is not on
    let window = NSPoint::new(left.floor(), bottom.floor());
    let far = NSPoint::new((left + width).ceil(), (bottom + height).ceil());
    Placement {
      window: NSRect::new(window, NSSize::new(far.x - window.x, far.y - window.y)),
      image: NSRect::new(
        NSPoint::new(left - window.x, bottom - window.y),
        NSSize::new(width, height),
      ),
    }
  }

  /// Converts a length in points to physical pixels.
  fn pixels(&self, points: f64) -> Result<i32> {
    let pixels = (points * self.factor).round();
    ensure!(
      pixels.abs() <= f64::from(i32::MAX),
      "screen has a length of {points} points at a scale factor of {}",
      self.factor
    );
    // checked above to be a whole number in range
    Ok(pixels as i32)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::watermark::position;

  fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
  }

  fn edges(screen: &Screen) -> (i32, i32, i32) {
    let work = screen.work_edges().unwrap();
    (work.left, work.right, work.bottom)
  }

  /// A 2x screen left of the primary one, with a Dock of 70 points and a menu
  /// bar of 25.
  fn screen(visible: NSRect) -> Screen {
    Screen {
      frame: rect(-1440.0, 100.0, 1440.0, 900.0),
      visible,
      factor: 2.0,
    }
  }

  #[test]
  fn a_dock_at_the_bottom_raises_the_bottom_edge() {
    let screen = screen(rect(-1440.0, 170.0, 1440.0, 805.0));
    assert_eq!(edges(&screen), (0, 2880, 1660));
  }

  #[test]
  fn a_dock_on_the_right_moves_the_right_edge() {
    let screen = screen(rect(-1440.0, 100.0, 1370.0, 875.0));
    assert_eq!(edges(&screen), (0, 2740, 1800));
  }

  #[test]
  fn a_dock_on_the_left_moves_the_left_edge() {
    let screen = screen(rect(-1370.0, 100.0, 1370.0, 875.0));
    assert_eq!(edges(&screen), (140, 2880, 1800));
  }

  #[test]
  fn the_image_is_measured_from_the_top_of_its_screen() {
    let screen = screen(rect(-1440.0, 170.0, 1440.0, 805.0));
    let size = (641, 95);
    let origin = position::origin(screen.work_edges().unwrap(), size, false);
    assert_eq!(origin, (2127, 1486));
    // 1486 pixels down from y = 1000 is 257, and the image's origin is its
    // lower edge, 47.5 points further down. the window takes the whole points
    // around -376.5..-56 and 209.5..257
    let placement = screen.place(origin, size);
    assert_eq!(placement.window, rect(-377.0, 209.0, 321.0, 48.0));
    assert_eq!(placement.image, rect(0.5, 0.5, 320.5, 47.5));
  }

  #[test]
  fn a_scale_factor_of_zero_is_an_error() {
    let screen = Screen {
      factor: 0.0,
      ..screen(rect(0.0, 0.0, 1.0, 1.0))
    };
    assert!(screen.scale_120().is_err());
  }
}
