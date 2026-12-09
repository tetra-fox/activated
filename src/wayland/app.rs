//! Client state and the handlers that turn compositor events into redraws.

use std::time::Duration;

use anyhow::{Context, Result};
use cosmic_protocols::output_management::v1::client::zcosmic_output_manager_v1::ZcosmicOutputManagerV1;
use smithay_client_toolkit::compositor::{CompositorHandler, CompositorState, Region};
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::reexports::calloop::LoopHandle;
use smithay_client_toolkit::reexports::calloop::timer::{TimeoutAction, Timer};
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
use wayland_protocols_plasma::output_order::v1::client::kde_output_order_v1::KdeOutputOrderV1;
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_manager_v1::ZwlrOutputManagerV1;

use super::overlay::{self, Overlay, Parts};
use super::scale;
use super::sources::Sources;
use crate::output::{self, Problem, Wanted};
use crate::render::{Renderer, Slot, Spec, Target};
use crate::watermark::position::Work;
use crate::watermark::units::Scale;

/// How long to wait before an overlay that the compositor closed is put back.
/// A compositor that keeps closing it gets one attempt per pause.
const RETRY: Duration = Duration::from_secs(1);

/// Namespace of the layer surface, for compositor rules.
const NAMESPACE: &str = "activated";

/// An overlay and the bitmap last rendered for it.
struct Shown {
  overlay: Overlay,
  slot: Slot,
  problem: Problem,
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

  renderer: Renderer,
  wanted: Wanted,
  /// Fed by the handlers in the primary module and by the Hyprland watcher.
  pub(super) sources: Sources,
  /// False until the compositor's initial state has arrived.
  started: bool,
  /// One overlay for each output the watermark shows on.
  shown: Vec<Shown>,
  /// The problem last met while putting an overlay on an output.
  creation: Problem,
  queue: QueueHandle<App>,
  event_loop: LoopHandle<'static, App>,
  /// Whether a retry after a closed overlay is already on its way.
  retrying: bool,
  /// Outputs whose overlay the compositor closed since the last retry.
  closed: Vec<WlOutput>,
  /// The closing last warned about, so that one a second is printed once.
  closing: Problem,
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
    event_loop: LoopHandle<'static, App>,
    spec: Spec,
    wanted: Wanted,
    high_contrast: bool,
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
    // all optional: without the first the scale is whole, without the others
    // the compositor names no primary output through a protocol
    let fractional = globals.bind(handle, 1..=1, ()).ok();
    let _: Option<KdeOutputOrderV1> = globals.bind(handle, 1..=1, ()).ok();
    // the primary flag came with version 3
    let head_extender: Option<ZcosmicOutputManagerV1> = globals.bind(handle, 3..=3, ()).ok();
    if head_extender.is_some() {
      // the heads the flag hangs on. their events lead to select()
      let _: Option<ZwlrOutputManagerV1> = globals.bind(handle, 1..=4, ()).ok();
    }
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
      renderer: Renderer::new(spec, high_contrast)?,
      wanted,
      sources: Sources {
        head_extender,
        ..Sources::default()
      },
      started: false,
      shown: Vec::new(),
      creation: Problem::default(),
      queue: handle.clone(),
      event_loop,
      retrying: false,
      closed: Vec::new(),
      closing: Problem::default(),
    })
  }

  /// Creates the overlays once the compositor's initial state is known.
  pub fn start(&mut self, handle: &QueueHandle<App>) {
    self.started = true;
    self.select(handle, None);
    let outputs = self.connected(None);
    let names: Vec<Option<&str>> = outputs.iter().map(|(_, name)| name.as_deref()).collect();
    output::warn_missing(&names, &self.wanted);
  }

  /// Returns the connected outputs and their names, in the order the
  /// compositor advertised them.
  ///
  /// `removed` is an output that is going away. It is still listed while its
  /// removal is being handled.
  fn connected(&self, removed: Option<&WlOutput>) -> Vec<(WlOutput, Option<String>)> {
    self
      .outputs
      .outputs()
      .filter(|output| Some(output) != removed)
      .map(|output| {
        let name = self.outputs.info(&output).and_then(|info| info.name);
        (output, name)
      })
      .collect()
  }

  /// Whether the primary output arrives through extended output heads.
  pub fn extends_heads(&self) -> bool {
    self.sources.head_extender.is_some()
  }

  /// Records Hyprland's default monitor and moves the overlays when it is a
  /// change.
  pub fn set_default_monitor(&mut self, name: Option<String>) {
    if self.sources.default_monitor != name {
      self.sources.default_monitor = name;
      let queue = self.queue.clone();
      self.select(&queue, None);
    }
  }

  /// Draws every overlay again when `high_contrast` is a change.
  pub fn set_high_contrast(&mut self, high_contrast: bool) {
    if self.renderer.set_high_contrast(high_contrast) {
      for index in 0..self.shown.len() {
        self.redraw(index);
      }
    }
  }

  /// Puts an overlay on every output the watermark belongs on and on no other.
  ///
  /// `removed` is an output that is going away.
  pub(super) fn select(&mut self, handle: &QueueHandle<App>, removed: Option<&WlOutput>) {
    if !self.started {
      return;
    }
    let outputs = self.connected(removed);
    let names: Vec<Option<&str>> = outputs.iter().map(|(_, name)| name.as_deref()).collect();
    let targets: Vec<&WlOutput> = output::pick(&names, self.sources.ranking(), &self.wanted)
      .into_iter()
      .map(|index| &outputs[index].0)
      .collect();

    // the overlays that leave go first, so their surfaces are gone before new
    // ones appear
    self
      .shown
      .retain(|shown| targets.contains(&shown.overlay.output()));
    for output in targets {
      if self
        .shown
        .iter()
        .any(|shown| shown.overlay.output() == output)
      {
        continue;
      }
      // an output that cannot take an overlay is left out. the others keep theirs
      let created = self.create_overlay(handle, output);
      let name = name_of(&self.outputs, output);
      self.creation.report(&name, &created);
      if let Ok(overlay) = created {
        self.shown.push(Shown {
          overlay,
          slot: Slot::default(),
          problem: Problem::default(),
        });
      }
    }
  }

  /// Warns about overlays the compositor closed on outputs that are still
  /// there, which a rule of the compositor may do again every time.
  fn warn_closed(&mut self) {
    let connected = self.connected(None);
    for output in std::mem::take(&mut self.closed) {
      let Some((_, name)) = connected.iter().find(|(other, _)| *other == output) else {
        continue;
      };
      let name = name.as_deref().unwrap_or("an output without a name");
      let message = format!("the compositor closed the watermark on {name}, putting it back");
      if let Some(message) = self.closing.note(Some(message)) {
        eprintln!("activated: warning: {message}");
      }
    }
  }

  /// Returns the place in `shown` of the overlay whose root surface is `surface`.
  fn index_of(&self, surface: &WlSurface) -> Option<usize> {
    self
      .shown
      .iter()
      .position(|shown| shown.overlay.is_root(surface))
  }

  fn create_overlay(&self, handle: &QueueHandle<App>, output: &WlOutput) -> Result<Overlay> {
    let factor = self
      .outputs
      .info(output)
      .map_or(1, |info| info.scale_factor);
    let scale = scale::from_factor(factor)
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

  /// Renders for the current scale and work area of the overlay at `index`
  /// and shows the result.
  fn redraw(&mut self, index: usize) {
    self.update(index, |_| Ok(()));
  }

  /// Applies `change` to the overlay at `index` and draws it again.
  ///
  /// A failure of either concerns this output alone: its watermark is hidden
  /// until a later event draws it, and the others stay as they are.
  fn update(&mut self, index: usize, change: impl FnOnce(&mut Overlay) -> Result<()>) {
    let result = change(&mut self.shown[index].overlay).and_then(|()| self.try_redraw(index));
    let Shown {
      overlay, problem, ..
    } = &mut self.shown[index];
    if result.is_err() {
      overlay.hide();
    }
    problem.report(&name_of(&self.outputs, overlay.output()), &result);
  }

  fn try_redraw(&mut self, index: usize) -> Result<()> {
    let Shown { overlay, slot, .. } = &mut self.shown[index];
    let Some(work) = overlay.work_area()? else {
      return Ok(());
    };
    let target = Target {
      scale: overlay.scale(),
      width: screen_width(&self.outputs, overlay.output())?,
      // layer shell tells the size of the work area and not where it starts
      work: Work {
        left: 0,
        right: work.physical.0,
        bottom: work.physical.1,
      },
    };
    let frame = self.renderer.frame(slot, &target)?;
    overlay.present(&mut self.pool, &frame, work.logical)
  }
}

/// Returns the name of `output` for a message.
fn name_of(outputs: &OutputState, output: &WlOutput) -> String {
  outputs
    .info(output)
    .and_then(|info| info.name)
    .unwrap_or_else(|| "an output without a name".to_owned())
}

/// Returns the width of `output` in physical pixels as it is oriented.
fn screen_width(outputs: &OutputState, output: &WlOutput) -> Result<i32> {
  let info = outputs.info(output).context("output has no description")?;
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

impl LayerShellHandler for App {
  fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
    if let Some(index) = self.index_of(layer.wl_surface()) {
      let shown = self.shown.remove(index);
      self.closed.push(shown.overlay.output().clone());
    }
    // the compositor closes the surface when its output goes away, and the
    // removal of that output selects where to show again. it may also close
    // it while the output stays, and then nothing else brings it back
    if self.retrying {
      return;
    }
    let retry = self
      .event_loop
      .insert_source(Timer::from_duration(RETRY), |_, (), app| {
        app.retrying = false;
        app.warn_closed();
        let queue = app.queue.clone();
        app.select(&queue, None);
        TimeoutAction::Drop
      });
    match retry {
      Ok(_) => self.retrying = true,
      Err(error) => eprintln!("activated: warning: cannot put a closed overlay back: {error}"),
    }
  }

  fn configure(
    &mut self,
    _: &Connection,
    _: &QueueHandle<Self>,
    layer: &LayerSurface,
    configure: LayerSurfaceConfigure,
    _serial: u32,
  ) {
    let Some(index) = self.index_of(layer.wl_surface()) else {
      return;
    };
    let (width, height) = configure.new_size;
    self.update(index, |overlay| {
      overlay.set_work_area(overlay::work_area_size(width, height)?);
      Ok(())
    });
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
    let Some(index) = self.index_of(surface) else {
      return;
    };
    // the fractional scale is the exact one where the compositor sends it
    if self.shown[index].overlay.has_fractional_scale() {
      return;
    }
    self.update(index, |overlay| {
      let scale = scale::from_factor(factor)
        .with_context(|| format!("compositor sent a scale factor of {factor}"))?;
      overlay.set_scale(scale);
      Ok(())
    });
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
    if let Some(index) = self
      .shown
      .iter()
      .position(|shown| shown.overlay.output() == &output)
    {
      self.redraw(index);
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
    object: &WpFractionalScaleV1,
    event: wp_fractional_scale_v1::Event,
    (): &(),
    _: &Connection,
    _: &QueueHandle<App>,
  ) {
    let wp_fractional_scale_v1::Event::PreferredScale { scale } = event else {
      return;
    };
    let Some(index) = app
      .shown
      .iter()
      .position(|shown| shown.overlay.is_fractional_scale(object))
    else {
      return;
    };
    app.update(index, |overlay| {
      let scale = Scale::from_120ths(scale)
        .with_context(|| format!("compositor sent a fractional scale of {scale}"))?;
      overlay.set_scale(scale);
      Ok(())
    });
  }
}

delegate_noop!(App: WpViewporter);
delegate_noop!(App: WpViewport);
delegate_noop!(App: WpFractionalScaleManagerV1);
delegate_registry!(App);
delegate_dispatch2!(App);
