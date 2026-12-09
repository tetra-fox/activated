//! Client state and the handlers that turn compositor events into redraws.

use anyhow::{Context, Result, anyhow};
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
  Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::subcompositor::SubcompositorState;
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};
use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_output::{Transform, WlOutput};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
  self, WpFractionalScaleV1,
};
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols_plasma::output_order::v1::client::kde_output_order_v1::{
  self, KdeOutputOrderV1,
};

use super::kde::OutputOrder;
use super::output;
use super::overlay::{self, Frame, Overlay, Parts};
use super::scale::Scale;
use crate::render::{self, Spec};
use crate::watermark::blend::Bitmap;
use crate::watermark::{position, units};

/// Namespace of the layer surface, for compositor rules.
const NAMESPACE: &str = "activated";

/// A rendered bitmap and the inputs it was rendered for.
struct Rendered {
  dpi: i32,
  screen_width: i32,
  bitmap: Bitmap,
}

pub struct App {
  registry: RegistryState,
  outputs: OutputState,
  compositor: CompositorState,
  subcompositor: SubcompositorState,
  shm: Shm,
  layer_shell: LayerShell,
  viewporter: WpViewporter,
  fractional: Option<WpFractionalScaleManagerV1>,
  pool: SlotPool,

  spec: Spec,
  wanted: Option<String>,
  order: OutputOrder,
  /// False until the compositor's initial state has arrived.
  started: bool,
  overlay: Option<Overlay>,
  rendered: Option<Rendered>,
  failure: Option<anyhow::Error>,
}

impl App {
  /// Binds the globals the overlay needs.
  ///
  /// # Errors
  ///
  /// Fails when the compositor lacks layer shell, viewporter, subsurfaces or
  /// shared memory.
  pub fn new(
    globals: &GlobalList,
    handle: &QueueHandle<App>,
    spec: Spec,
    wanted: Option<String>,
  ) -> Result<App> {
    let compositor =
      CompositorState::bind(globals, handle).context("compositor lacks wl_compositor")?;
    let subcompositor =
      SubcompositorState::bind(compositor.wl_compositor().clone(), globals, handle)
        .context("compositor lacks wl_subcompositor")?;
    let shm = Shm::bind(globals, handle).context("compositor lacks wl_shm")?;
    let layer_shell =
      LayerShell::bind(globals, handle).context("compositor lacks zwlr_layer_shell_v1")?;
    let viewporter = globals
      .bind(handle, 1..=1, ())
      .context("compositor lacks wp_viewporter")?;
    // both are optional: without the first the scale is whole, without the
    // second the first output stands in for the primary one
    let fractional = globals.bind(handle, 1..=1, ()).ok();
    let _: Option<KdeOutputOrderV1> = globals.bind(handle, 1..=1, ()).ok();
    // grows on demand, one page holds the 1x1 root buffer
    let pool = SlotPool::new(4096, &shm).context("cannot create shared memory")?;

    Ok(App {
      registry: RegistryState::new(globals),
      outputs: OutputState::new(globals, handle),
      compositor,
      subcompositor,
      shm,
      layer_shell,
      viewporter,
      fractional,
      pool,
      spec,
      wanted,
      order: OutputOrder::default(),
      started: false,
      overlay: None,
      rendered: None,
      failure: None,
    })
  }

  /// Creates the overlay once the compositor's initial state is known.
  pub fn start(&mut self, handle: &QueueHandle<App>) {
    self.started = true;
    self.select(handle, None);
    if self.overlay.is_none()
      && let Some(wanted) = &self.wanted
    {
      eprintln!("activated: output {wanted} is not connected, waiting for it");
    }
  }

  /// Returns the error a handler ran into, if any.
  pub fn take_failure(&mut self) -> Result<()> {
    self.failure.take().map_or(Ok(()), Err)
  }

  /// Moves the overlay to the output it belongs on, if that changed.
  ///
  /// `removed` is an output that is going away. It is still listed while its
  /// removal is being handled.
  fn select(&mut self, handle: &QueueHandle<App>, removed: Option<&WlOutput>) {
    if !self.started {
      return;
    }
    let outputs: Vec<WlOutput> = self
      .outputs
      .outputs()
      .filter(|output| Some(output) != removed)
      .collect();
    let infos: Vec<_> = outputs
      .iter()
      .map(|output| self.outputs.info(output))
      .collect();
    let names: Vec<Option<&str>> = infos
      .iter()
      .map(|info| info.as_ref().and_then(|info| info.name.as_deref()))
      .collect();
    let target =
      output::pick(&names, self.order.names(), self.wanted.as_deref()).map(|index| &outputs[index]);

    if self.overlay.as_ref().map(Overlay::output) == target {
      return;
    }
    // the old overlay goes first, so its surfaces are gone before new ones appear
    self.overlay = None;
    if let Some(output) = target {
      match self.create_overlay(handle, output) {
        Ok(overlay) => self.overlay = Some(overlay),
        Err(error) => self.failure = Some(error),
      }
    }
  }

  fn create_overlay(&self, handle: &QueueHandle<App>, output: &WlOutput) -> Result<Overlay> {
    let factor = self
      .outputs
      .info(output)
      .map_or(1, |info| info.scale_factor);
    let scale = Scale::from_factor(factor)
      .with_context(|| format!("compositor sent a scale factor of {factor}"))?;
    let surface = self.compositor.create_surface(handle);
    let layer = self.layer_shell.create_layer_surface(
      handle,
      surface,
      Layer::Overlay,
      Some(NAMESPACE),
      Some(output),
    );
    let root = layer.wl_surface();
    let (subsurface, child) = self.subcompositor.create_subsurface(root.clone(), handle);
    let parts = Parts {
      root_viewport: self.viewporter.get_viewport(root, handle, ()),
      child_viewport: self.viewporter.get_viewport(&child, handle, ()),
      fractional: self
        .fractional
        .as_ref()
        .map(|manager| manager.get_fractional_scale(root, handle, ())),
      subsurface,
      child,
      output: output.clone(),
      layer,
    };
    let empty = Region::new(&self.compositor).expect("wl_compositor is bound");
    Ok(Overlay::new(parts, empty.wl_region(), scale))
  }

  /// Renders for the overlay's current scale and work area and shows the result.
  fn redraw(&mut self) {
    if let Err(error) = self.try_redraw() {
      self.failure = Some(error);
    }
  }

  fn try_redraw(&mut self) -> Result<()> {
    let Some(overlay) = &self.overlay else {
      return Ok(());
    };
    let Some(work) = overlay.work_area()? else {
      return Ok(());
    };
    let dpi = units::dpi(overlay.scale().as_120ths());
    let screen_width = self.screen_width(overlay.output())?;

    let rendered = match self.rendered.take() {
      Some(rendered) if rendered.dpi == dpi && rendered.screen_width == screen_width => rendered,
      _ => Rendered {
        dpi,
        screen_width,
        bitmap: render::render(&self.spec, dpi, screen_width)?,
      },
    };
    let bitmap = &self.rendered.insert(rendered).bitmap;
    let size = (
      i32::try_from(bitmap.width())?,
      i32::try_from(bitmap.height())?,
    );
    let frame = Frame {
      bitmap,
      size,
      origin: position::origin(work.physical, size),
    };
    overlay.present(&mut self.pool, &frame, work.logical)
  }

  /// Returns the width of `output` in physical pixels as it is oriented.
  fn screen_width(&self, output: &WlOutput) -> Result<i32> {
    let info = self
      .outputs
      .info(output)
      .context("output has no description")?;
    let mode = info
      .modes
      .iter()
      .find(|mode| mode.current)
      .context("output has no current mode")?;
    let (width, height) = mode.dimensions;
    Ok(match info.transform {
      Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270 => height,
      _ => width,
    })
  }
}

impl LayerShellHandler for App {
  fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
    // the compositor closes the surface when its output goes away. the
    // removal of that output selects where to show again
    self.overlay = None;
  }

  fn configure(
    &mut self,
    _: &Connection,
    _: &QueueHandle<Self>,
    _: &LayerSurface,
    configure: LayerSurfaceConfigure,
    _serial: u32,
  ) {
    let Some(overlay) = &mut self.overlay else {
      return;
    };
    let (width, height) = configure.new_size;
    match overlay::work_area_size(width, height) {
      Ok(size) => {
        overlay.set_work_area(size);
        self.redraw();
      }
      Err(error) => self.failure = Some(error),
    }
  }
}

impl CompositorHandler for App {
  fn scale_factor_changed(
    &mut self,
    _: &Connection,
    _: &QueueHandle<Self>,
    surface: &WlSurface,
    factor: i32,
  ) {
    let Some(overlay) = &mut self.overlay else {
      return;
    };
    // the fractional scale is the exact one where the compositor sends it
    if !overlay.is_root(surface) || overlay.has_fractional_scale() {
      return;
    }
    match Scale::from_factor(factor) {
      Some(scale) => {
        overlay.set_scale(scale);
        self.redraw();
      }
      None => self.failure = Some(anyhow!("compositor sent a scale factor of {factor}")),
    }
  }

  fn transform_changed(
    &mut self,
    _: &Connection,
    _: &QueueHandle<Self>,
    _: &WlSurface,
    _: Transform,
  ) {
  }

  fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _time: u32) {}

  fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &WlOutput) {}

  fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &WlOutput) {}
}

impl OutputHandler for App {
  fn output_state(&mut self) -> &mut OutputState {
    &mut self.outputs
  }

  fn new_output(&mut self, _: &Connection, handle: &QueueHandle<Self>, _: WlOutput) {
    self.select(handle, None);
  }

  fn update_output(&mut self, _: &Connection, handle: &QueueHandle<Self>, output: WlOutput) {
    self.select(handle, None);
    // a new mode or rotation changes the width the text wraps at
    if self
      .overlay
      .as_ref()
      .is_some_and(|overlay| overlay.output() == &output)
    {
      self.redraw();
    }
  }

  fn output_destroyed(&mut self, _: &Connection, handle: &QueueHandle<Self>, output: WlOutput) {
    self.select(handle, Some(&output));
  }
}

impl ShmHandler for App {
  fn shm_state(&mut self) -> &mut Shm {
    &mut self.shm
  }
}

impl ProvidesRegistryState for App {
  fn registry(&mut self) -> &mut RegistryState {
    &mut self.registry
  }
  registry_handlers![OutputState];
}

impl Dispatch<WpFractionalScaleV1, ()> for App {
  fn event(
    app: &mut App,
    _: &WpFractionalScaleV1,
    event: wp_fractional_scale_v1::Event,
    (): &(),
    _: &Connection,
    _: &QueueHandle<App>,
  ) {
    let wp_fractional_scale_v1::Event::PreferredScale { scale } = event else {
      return;
    };
    let Some(overlay) = &mut app.overlay else {
      return;
    };
    match Scale::from_120ths(scale) {
      Some(scale) => {
        overlay.set_scale(scale);
        app.redraw();
      }
      None => app.failure = Some(anyhow!("compositor sent a fractional scale of {scale}")),
    }
  }
}

impl Dispatch<KdeOutputOrderV1, ()> for App {
  fn event(
    app: &mut App,
    _: &KdeOutputOrderV1,
    event: kde_output_order_v1::Event,
    (): &(),
    _: &Connection,
    handle: &QueueHandle<App>,
  ) {
    if app.order.handle(event) {
      app.select(handle, None);
    }
  }
}

delegate_noop!(App: WpViewporter);
delegate_noop!(App: WpViewport);
delegate_noop!(App: WpFractionalScaleManagerV1);
delegate_registry!(App);
delegate_dispatch2!(App);
