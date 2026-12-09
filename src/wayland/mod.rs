//! The Wayland backend: a click-through layer-shell overlay on one output.

mod app;
mod cosmic;
mod hyprland;
mod kde;
mod overlay;
mod primary;
mod scale;

use anyhow::{Context, Result};
use wayland_client::Connection;
use wayland_client::globals::registry_queue_init;

use crate::render::Spec;
use app::App;

/// Shows `spec` as an overlay until the compositor connection ends.
///
/// `output` names the output to show on. Without it the primary output is used
/// where the compositor announces one, and the first output elsewhere.
///
/// # Errors
///
/// Fails when no compositor is reachable, when it lacks a protocol the overlay
/// needs, when the connection breaks, or when the watermark cannot be rendered.
pub fn run(spec: Spec, output: Option<String>) -> Result<()> {
  let connection =
    Connection::connect_to_env().context("cannot connect to a Wayland compositor")?;
  let (globals, mut queue) =
    registry_queue_init(&connection).context("cannot list Wayland globals")?;
  let handle = queue.handle();
  let mut app = App::new(&globals, &handle, spec, output)?;

  // delivers the events of the objects bound in App::new: the details of
  // every output and the output order
  queue.roundtrip(&mut app)?;
  if app.extends_heads() {
    // the head extensions were requested while handling the first round, so
    // the primary output arrives one round later
    queue.roundtrip(&mut app)?;
  }
  app.start(&handle);

  loop {
    queue.blocking_dispatch(&mut app)?;
    app.take_failure()?;
  }
}
