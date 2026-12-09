//! The handlers that feed the compositor's primary output into the app.

use cosmic_protocols::output_management::v1::client::zcosmic_output_head_v1::{
  self, ZcosmicOutputHeadV1,
};
use cosmic_protocols::output_management::v1::client::zcosmic_output_manager_v1::ZcosmicOutputManagerV1;
use wayland_client::{
  Connection, Dispatch, Proxy, QueueHandle, delegate_noop, event_created_child,
};
use wayland_protocols_plasma::output_order::v1::client::kde_output_order_v1::{
  self, KdeOutputOrderV1,
};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_head_v1::{
  self, ZwlrOutputHeadV1,
};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_manager_v1::{
  self, ZwlrOutputManagerV1,
};
use wayland_protocols_wlr::output_management::v1::client::zwlr_output_mode_v1::{
  self, ZwlrOutputModeV1,
};

use super::app::App;

impl Dispatch<KdeOutputOrderV1, ()> for App {
  fn event(
    app: &mut App,
    _: &KdeOutputOrderV1,
    event: kde_output_order_v1::Event,
    (): &(),
    _: &Connection,
    _: &QueueHandle<App>,
  ) {
    if app.sources.order.handle(event) {
      app.select(None);
    }
  }
}

impl Dispatch<ZwlrOutputManagerV1, ()> for App {
  fn event(
    app: &mut App,
    _: &ZwlrOutputManagerV1,
    event: zwlr_output_manager_v1::Event,
    (): &(),
    _: &Connection,
    handle: &QueueHandle<App>,
  ) {
    match event {
      zwlr_output_manager_v1::Event::Head { head } => {
        if let Some(extender) = &app.sources.head_extender {
          let extension = extender.get_head(&head, handle, head.id().protocol_id());
          app.sources.head_extensions.push(extension);
        }
      }
      zwlr_output_manager_v1::Event::Done { .. } => {
        let changed = app.sources.heads.done();
        if changed {
          app.select(None);
        }
      }
      // finished ends the manager, which leaves the last primary in place
      _ => {}
    }
  }

  event_created_child!(App, ZwlrOutputManagerV1, [
    zwlr_output_manager_v1::EVT_HEAD_OPCODE => (ZwlrOutputHeadV1, ()),
  ]);
}

impl Dispatch<ZwlrOutputHeadV1, ()> for App {
  fn event(
    app: &mut App,
    head: &ZwlrOutputHeadV1,
    event: zwlr_output_head_v1::Event,
    (): &(),
    _: &Connection,
    _: &QueueHandle<App>,
  ) {
    let id = head.id().protocol_id();
    match event {
      zwlr_output_head_v1::Event::Name { name } => app.sources.heads.name(id, name),
      zwlr_output_head_v1::Event::Finished => {
        // the extension goes first, so that no event of it can mark a head
        // that reuses the id
        let extensions = &mut app.sources.head_extensions;
        for extension in extensions.extract_if(.., |extension| extension.data() == Some(&id)) {
          extension.release();
        }
        app.sources.heads.removed(id);
        if head.version() >= zwlr_output_head_v1::REQ_RELEASE_SINCE {
          head.release();
        }
      }
      // modes, position and the rest do not decide which output is primary
      _ => {}
    }
  }

  event_created_child!(App, ZwlrOutputHeadV1, [
    zwlr_output_head_v1::EVT_MODE_OPCODE => (ZwlrOutputModeV1, ()),
  ]);
}

/// The data is the protocol id of the head the object extends.
impl Dispatch<ZcosmicOutputHeadV1, u32> for App {
  fn event(
    app: &mut App,
    _: &ZcosmicOutputHeadV1,
    event: zcosmic_output_head_v1::Event,
    &id: &u32,
    _: &Connection,
    _: &QueueHandle<App>,
  ) {
    if let zcosmic_output_head_v1::Event::XwaylandPrimary { state } = event {
      app.sources.heads.primary(id, state != 0);
    }
  }
}

impl Dispatch<ZwlrOutputModeV1, ()> for App {
  fn event(
    _: &mut App,
    mode: &ZwlrOutputModeV1,
    event: zwlr_output_mode_v1::Event,
    (): &(),
    _: &Connection,
    _: &QueueHandle<App>,
  ) {
    // the size and rate of a mode do not decide which output is primary
    if let zwlr_output_mode_v1::Event::Finished = event
      && mode.version() >= zwlr_output_mode_v1::REQ_RELEASE_SINCE
    {
      mode.release();
    }
  }
}

delegate_noop!(App: ZcosmicOutputManagerV1);
