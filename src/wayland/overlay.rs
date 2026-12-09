//! The surfaces of the overlay and what is attached to them.
//!
//! A root layer surface spans the work area of its output and shows nothing.
//! The watermark is a subsurface of it, so the root's size gives the work area
//! and the subsurface can sit at any position inside it.
//!
//! Layer shell gives the size of the work area and no offset, so the watermark
//! is placed from the work area's own corner. Windows measures from the
//! monitor's corner. The two agree unless a panel sits at the top or left
//! edge, where the result is further right or down by 5% of that panel.

use anyhow::{Context, Result, bail};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{Anchor, KeyboardInteractivity, LayerSurface};
use smithay_client_toolkit::shm::slot::SlotPool;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_region::WlRegion;
use wayland_client::protocol::wl_shm::Format;
use wayland_client::protocol::wl_subsurface::WlSubsurface;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::WpFractionalScaleV1;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;

use super::scale;
use crate::render::Frame;
use crate::watermark::blend::{BYTES_PER_PIXEL, Bitmap};
use crate::watermark::units::Scale;

/// The Wayland objects of one overlay, created by the caller.
pub struct Parts {
  /// Layer surface on the overlay layer of `output`.
  pub layer: LayerSurface,
  /// Viewport of the layer surface.
  pub root_viewport: WpViewport,
  /// Surface the watermark is attached to.
  pub child: WlSurface,
  /// Subsurface role of `child` under the layer surface.
  pub subsurface: WlSubsurface,
  /// Viewport of `child`.
  pub child_viewport: WpViewport,
  /// Fractional scale of the layer surface, where the compositor offers it.
  pub fractional: Option<WpFractionalScaleV1>,
  /// Output the layer surface is on.
  pub output: WlOutput,
}

/// The work area of an output: the part panels leave free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
  /// Width and height in logical units.
  pub logical: (i32, i32),
  /// Width and height in physical pixels.
  pub physical: (i32, i32),
}

/// Reads the logical size of the work area from a configure.
///
/// A zero in either direction leaves the size to the client, which for this
/// surface means there is no work area to draw in.
///
/// # Errors
///
/// Fails when a length does not fit in an `i32`.
pub fn work_area_size(width: u32, height: u32) -> Result<Option<(i32, i32)>> {
  let (Ok(logical_width), Ok(logical_height)) = (i32::try_from(width), i32::try_from(height))
  else {
    bail!("compositor sent a work area of {width}x{height}");
  };
  Ok((width > 0 && height > 0).then_some((logical_width, logical_height)))
}

/// An overlay on one output.
pub struct Overlay {
  parts: Parts,
  scale: Scale,
  /// Logical size of the work area, known after a configure that has one.
  work: Option<(i32, i32)>,
}

impl Overlay {
  /// Sets the surfaces up and asks the compositor for the work area.
  ///
  /// `empty` is a region without area. `scale` is used until the compositor
  /// sends one for the surface.
  pub fn new(parts: Parts, empty: &WlRegion, scale: Scale) -> Overlay {
    let layer = &parts.layer;
    // anchored to all edges with no size of its own, the surface is given the
    // area other layer surfaces' exclusive zones leave free
    layer.set_anchor(Anchor::all());
    layer.set_size(0, 0);
    layer.set_exclusive_zone(0);
    layer.set_keyboard_interactivity(KeyboardInteractivity::None);
    // an empty input region lets pointer events fall through to what is below
    layer.wl_surface().set_input_region(Some(empty));
    parts.child.set_input_region(Some(empty));
    // a layer surface is configured after a commit without a buffer
    layer.commit();
    Overlay {
      parts,
      scale,
      work: None,
    }
  }

  /// Output the overlay is on.
  pub fn output(&self) -> &WlOutput {
    &self.parts.output
  }

  /// Whether `surface` is the overlay's layer surface.
  pub fn is_root(&self, surface: &WlSurface) -> bool {
    self.parts.layer.wl_surface() == surface
  }

  /// Whether the compositor reports a fractional scale for the overlay.
  /// Whether `object` reports the scale of this overlay.
  pub fn is_fractional_scale(&self, object: &WpFractionalScaleV1) -> bool {
    self.parts.fractional.as_ref() == Some(object)
  }

  pub fn has_fractional_scale(&self) -> bool {
    self.parts.fractional.is_some()
  }

  /// Scale of the overlay's output.
  pub fn scale(&self) -> Scale {
    self.scale
  }

  /// Records a scale sent by the compositor.
  pub fn set_scale(&mut self, scale: Scale) {
    self.scale = scale;
  }

  /// The work area, once the compositor has sent one.
  ///
  /// # Errors
  ///
  /// Fails when the work area at the current scale has more physical pixels
  /// than an `i32` holds.
  pub fn work_area(&self) -> Result<Option<WorkArea>> {
    let Some(logical) = self.work else {
      return Ok(None);
    };
    let physical =
      scale::to_physical(self.scale, logical.0).zip(scale::to_physical(self.scale, logical.1));
    let physical = physical.with_context(|| {
      let scale = self.scale.as_120ths();
      format!(
        "compositor sent a work area of {}x{} at a scale of {scale}/120",
        logical.0, logical.1
      )
    })?;
    Ok(Some(WorkArea { logical, physical }))
  }

  /// Records the logical size of the work area from a configure, `None` for
  /// a configure without one.
  pub fn set_work_area(&mut self, size: Option<(i32, i32)>) {
    self.work = size;
  }

  /// Shows `frame` on a work area of `work` logical units.
  ///
  /// # Errors
  ///
  /// Fails when the shared memory for a buffer cannot be set up, or when the
  /// frame lies outside the coordinates a surface can have.
  pub fn present(&self, pool: &mut SlotPool, frame: &Frame, work: (i32, i32)) -> Result<()> {
    let Parts {
      layer,
      root_viewport,
      child,
      subsurface,
      child_viewport,
      ..
    } = &self.parts;

    if frame.is_empty() {
      child.attach(None, 0, 0);
    } else {
      let placement = scale::place(self.scale, frame.origin, frame.size)
        .context("watermark does not fit in surface coordinates")?;
      let (width, height) = placement.buffer;
      let stride = width
        .checked_mul(i32::try_from(BYTES_PER_PIXEL)?)
        .context("watermark is too wide")?;
      let (buffer, canvas) = pool
        .create_buffer(width, height, stride, Format::Argb8888)
        .context("cannot create the watermark buffer")?;
      copy(
        frame.bitmap,
        canvas,
        usize::try_from(stride)?,
        placement.inset,
      )?;
      subsurface.set_position(placement.position.0, placement.position.1);
      child_viewport.set_destination(placement.size.0, placement.size.1);
      buffer
        .attach_to(child)
        .context("cannot attach the watermark buffer")?;
      child.damage_buffer(0, 0, width, height);
    }
    // the subsurface is synchronized, so this applies with the root's commit
    child.commit();

    let (buffer, canvas) = pool
      .create_buffer(1, 1, 4, Format::Argb8888)
      .context("cannot create the root buffer")?;
    canvas.fill(0);
    root_viewport.set_destination(work.0, work.1);
    buffer
      .attach_to(layer.wl_surface())
      .context("cannot attach the root buffer")?;
    layer.wl_surface().damage_buffer(0, 0, 1, 1);
    layer.commit();
    Ok(())
  }
}

/// Clears `canvas` and copies `bitmap` into it at `inset`.
fn copy(bitmap: &Bitmap, canvas: &mut [u8], stride: usize, inset: (i32, i32)) -> Result<()> {
  let left = usize::try_from(inset.0)? * BYTES_PER_PIXEL;
  let top = usize::try_from(inset.1)?;
  let row_bytes = bitmap.width() * BYTES_PER_PIXEL;
  // a pool hands out memory of earlier buffers
  canvas.fill(0);
  let rows = canvas.chunks_exact_mut(stride).skip(top);
  for (source, target) in bitmap.data().chunks_exact(row_bytes).zip(rows) {
    target[left..left + row_bytes].copy_from_slice(source);
  }
  Ok(())
}

impl Overlay {
  /// Takes the watermark off the screen and keeps the surface, so that a
  /// later frame can show it again.
  pub fn hide(&self) {
    let Parts { layer, child, .. } = &self.parts;
    child.attach(None, 0, 0);
    // the subsurface is synchronized, so this applies with the root's commit
    child.commit();
    layer.commit();
  }
}

impl Drop for Overlay {
  fn drop(&mut self) {
    let Parts {
      root_viewport,
      child,
      subsurface,
      child_viewport,
      fractional,
      ..
    } = &self.parts;
    if let Some(fractional) = fractional {
      fractional.destroy();
    }
    child_viewport.destroy();
    root_viewport.destroy();
    subsurface.destroy();
    child.destroy();
    // the layer surface destroys its role and surface when it drops
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_configure_with_a_zero_length_has_no_work_area() {
    assert_eq!(work_area_size(0, 1080).unwrap(), None);
    assert_eq!(work_area_size(1920, 0).unwrap(), None);
    assert_eq!(work_area_size(1920, 1080).unwrap(), Some((1920, 1080)));
  }

  #[test]
  fn a_length_past_i32_is_an_error() {
    assert!(work_area_size(u32::MAX, 1080).is_err());
  }
}
