//! The window of the overlay and the image it shows.

use anyhow::{Context, Result};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
  NSBackingStoreType, NSColor, NSScreenSaverWindowLevel, NSWindow, NSWindowCollectionBehavior,
  NSWindowStyleMask,
};
use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::{
  CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
  CGImageByteOrderInfo,
};
use objc2_foundation::NSRect;
use objc2_quartz_core::{CALayer, CATransaction};

use super::geometry::Placement;
use crate::watermark::blend::{BYTES_PER_PIXEL, Bitmap};

/// Bits in one channel of a pixel.
const BITS_PER_CHANNEL: usize = 8;

/// A borderless window that shows one image and takes no input.
pub struct Overlay {
  window: Retained<NSWindow>,
  /// Layer of the image, inside the layer the window's view hosts.
  image: Retained<CALayer>,
}

impl Overlay {
  /// Creates the window without showing it.
  ///
  /// # Errors
  ///
  /// Fails when the window has no content view.
  pub fn new(mtm: MainThreadMarker) -> Result<Overlay> {
    // SAFETY: a borderless buffered window is a valid combination. AppKit
    // releases a window on close by default, which the next call turns off
    // before anything can close it
    let window = unsafe {
      NSWindow::initWithContentRect_styleMask_backing_defer(
        NSWindow::alloc(mtm),
        NSRect::ZERO,
        NSWindowStyleMask::Borderless,
        NSBackingStoreType::Buffered,
        false,
      )
    };
    // SAFETY: false stops AppKit from releasing the window on close, so the
    // Retained stays its only owner
    unsafe { window.setReleasedWhenClosed(false) };
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    window.setHasShadow(false);
    window.setIgnoresMouseEvents(true);
    // above the Dock, the menu bar and menus, as the Windows band is above
    // the taskbar
    window.setLevel(NSScreenSaverWindowLevel);
    window.setCollectionBehavior(
      NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::Stationary
        | NSWindowCollectionBehavior::IgnoresCycle
        | NSWindowCollectionBehavior::FullScreenAuxiliary,
    );
    // hiding the application with the others would take the watermark away
    window.setCanHide(false);

    let root = CALayer::new();
    let image = CALayer::new();
    root.addSublayer(&image);
    let view = window.contentView().context("window has no content view")?;
    // set before the view wants a layer, the view hosts this one and draws
    // nothing into it
    view.setLayer(Some(&root));
    view.setWantsLayer(true);
    Ok(Overlay { window, image })
  }

  /// Shows `bitmap` at `placement`, on a screen of `factor` pixels per point
  /// whose colors are in `space`.
  ///
  /// # Errors
  ///
  /// Fails when Core Graphics cannot make an image of the bitmap.
  pub fn show(
    &self,
    bitmap: &Bitmap,
    placement: &Placement,
    factor: f64,
    space: &CGColorSpace,
  ) -> Result<()> {
    let contents = image(bitmap, space)?;
    self.window.setFrame_display(placement.window, true);
    CATransaction::begin();
    // a layer animates to new contents and a new frame unless its actions are off
    CATransaction::setDisableActions(true);
    self.image.setFrame(placement.image);
    self.image.setContentsScale(factor);
    // SAFETY: a CGImage is one of the objects a layer accepts as contents
    unsafe { self.image.setContents(Some(contents.as_ref())) };
    CATransaction::commit();
    self.window.orderFrontRegardless();
    Ok(())
  }

  /// Takes the window off the screen.
  pub fn hide(&self) {
    self.window.orderOut(None);
  }
}

/// Wraps the pixels of `bitmap` in an image whose colors are in `space`.
fn image(bitmap: &Bitmap, space: &CGColorSpace) -> Result<CFRetained<CGImage>> {
  let data = CFData::from_bytes(bitmap.data());
  let provider =
    CGDataProvider::with_cf_data(Some(&data)).context("cannot wrap the watermark's pixels")?;
  // BGRA bytes are a 32-bit little-endian pixel with alpha first
  let layout =
    CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0);
  // SAFETY: the data holds height rows of width pixels in the stated layout,
  // and a null decode array leaves the values as they are
  unsafe {
    CGImage::new(
      bitmap.width(),
      bitmap.height(),
      BITS_PER_CHANNEL,
      BITS_PER_CHANNEL * BYTES_PER_PIXEL,
      bitmap.width() * BYTES_PER_PIXEL,
      Some(space),
      layout,
      Some(&provider),
      std::ptr::null(),
      false,
      CGColorRenderingIntent::RenderingIntentDefault,
    )
  }
  .context("cannot make an image of the watermark")
}
