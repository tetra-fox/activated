//! The Wayland backend: a click-through layer-shell overlay on each chosen output.

mod app;
mod contrast;
mod cosmic;
mod hyprland;
mod kde;
mod overlay;
mod primary;
mod scale;
mod sources;

use anyhow::{Context, Result, anyhow};
use smithay_client_toolkit::reexports::calloop::EventLoop;
use smithay_client_toolkit::reexports::calloop::channel::{self, Event};
use smithay_client_toolkit::reexports::calloop_wayland_source::WaylandSource;
use wayland_client::Connection;
use wayland_client::globals::registry_queue_init;

use crate::output::Wanted;
use crate::render::Spec;
use app::App;

/// Context of a failure while the compositor's initial state is read.
const INITIAL_STATE: &str = "cannot read the compositor's initial state";

/// Shows `spec` as an overlay until the compositor connection ends.
///
/// The primary output is the one the compositor announces as such, and the
/// first output where it announces none. `high_contrast` is `None` to follow
/// the desktop's contrast preference.
///
/// # Errors
///
/// Fails when no compositor is reachable, when it lacks a protocol the overlay
/// needs, when the font cannot be read, or when the connection breaks.
pub fn run(spec: Spec, wanted: Wanted, high_contrast: Option<bool>) -> Result<()> {
  let connection =
    Connection::connect_to_env().context("cannot connect to a Wayland compositor")?;
  let (globals, mut queue) =
    registry_queue_init(&connection).context("cannot list Wayland globals")?;
  let handle = queue.handle();
  let mut event_loop: EventLoop<App> =
    EventLoop::try_new().context("cannot create an event loop")?;
  let sources = event_loop.handle();
  // the preference arrives later and off is what Windows starts from
  let mut app = App::new(
    &globals,
    &handle,
    sources.clone(),
    spec,
    wanted,
    high_contrast.unwrap_or(false),
  )?;

  // delivers the events of the objects bound in App::new: the details of
  // every output and the output order
  queue.roundtrip(&mut app).context(INITIAL_STATE)?;
  if app.extends_heads() {
    // the head extensions were requested while handling the first round, so
    // the primary output arrives one round later
    queue.roundtrip(&mut app).context(INITIAL_STATE)?;
  }
  // the watcher listens before the first value is read, so no reload falls
  // between the two
  let (sender, receiver) = channel::channel();
  sources
    .insert_source(receiver, |event, (), app: &mut App| {
      // the other event is the end of the thread, which leaves the last
      // monitor in place
      if let Event::Msg(name) = event {
        app.set_default_monitor(name);
      }
    })
    .map_err(|error| anyhow!("cannot watch Hyprland's default monitor: {error}"))?;
  hyprland::watch(sender)?;
  // read before the overlays are made, so the watermark does not start on
  // one monitor and move to another
  match hyprland::default_monitor() {
    Ok(name) => app.set_default_monitor(name),
    Err(error) => {
      eprintln!("activated: warning: cannot ask Hyprland for its default monitor: {error:#}");
    }
  }
  app.start();

  WaylandSource::new(connection, queue)
    .insert(sources.clone())
    .map_err(|error| anyhow!("cannot watch the compositor connection: {error}"))?;
  if high_contrast.is_none() {
    let (sender, receiver) = channel::channel();
    sources
      .insert_source(receiver, |event, (), app: &mut App| {
        // the other event is the end of the thread, which leaves the last
        // preference in place
        if let Event::Msg(high_contrast) = event {
          app.set_high_contrast(high_contrast);
        }
      })
      .map_err(|error| anyhow!("cannot watch the contrast preference: {error}"))?;
    contrast::watch(sender)?;
  }

  // runs until the compositor connection breaks. a problem on one output is
  // dealt with where it happens
  event_loop
    .run(None, &mut app, |_| {})
    .context("compositor connection broke")?;
  Err(anyhow!("event loop ended"))
}
