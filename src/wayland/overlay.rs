//! The surfaces of the overlay and what is attached to them.
//!
//! A root layer surface spans the work area of its output and shows nothing.
//! The watermark is a subsurface of it, so the root's size gives the work area
//! and the subsurface can sit at any position inside it.

use anyhow::{Context, Result};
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

use super::scale::{self, Scale};
use crate::watermark::blend::{BYTES_PER_PIXEL, Bitmap};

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

/// An overlay on one output.
pub struct Overlay {
  parts: Parts,
  scale: Scale,
  /// Logical size of the work area, known after the first configure.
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
    // without an input region pointer events fall through to what is below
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

  /// Size of the work area in physical pixels, once the compositor has sent it.
  pub fn work_area(&self) -> Option<(i32, i32)> {
    let (width, height) = self.work?;
    Some((
      self.scale.to_physical(width),
      self.scale.to_physical(height),
    ))
  }

  /// Records the logical size of the work area from a configure.
  pub fn set_work_area(&mut self, size: (i32, i32)) {
    self.work = Some(size);
  }

  /// Shows `bitmap` with its corner at `origin` physical pixels in the work area.
  ///
  /// Does nothing before the first configure.
  ///
  /// # Errors
  ///
  /// Fails when the shared memory for a buffer cannot be set up.
  pub fn present(&self, pool: &mut SlotPool, bitmap: &Bitmap, origin: (i32, i32)) -> Result<()> {
    let Some(work) = self.work else { return Ok(()) };
    let Parts {
      layer,
      root_viewport,
      child,
      subsurface,
      child_viewport,
      ..
    } = &self.parts;

    if bitmap.width() == 0 || bitmap.height() == 0 {
      child.attach(None, 0, 0);
    } else {
      let size = (
        i32::try_from(bitmap.width())?,
        i32::try_from(bitmap.height())?,
      );
      let placement = scale::place(self.scale, origin, size);
      let (width, height) = placement.buffer;
      let stride = width * i32::try_from(BYTES_PER_PIXEL)?;
      let (buffer, canvas) = pool
        .create_buffer(width, height, stride, Format::Argb8888)
        .context("cannot create the watermark buffer")?;
      copy(bitmap, canvas, usize::try_from(stride)?, placement.inset)?;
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
