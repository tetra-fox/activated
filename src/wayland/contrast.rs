//! The desktop's contrast preference, read from the settings portal over D-Bus.
//!
//! No Wayland protocol carries the preference. Desktops publish it as the
//! `contrast` key of the portal's appearance settings.

use std::thread;

use anyhow::{Context, Result};
use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::export::ordered_stream::OrderedStreamExt;
use zbus::{OwnedVariant, Variant};

/// Namespace of the portal's appearance settings.
const NAMESPACE: &str = "org.freedesktop.appearance";

/// Key of the contrast preference in that namespace.
const KEY: &str = "contrast";

/// Value of the preference that asks for more contrast.
const HIGH: u32 = 1;

#[zbus::proxy(
  interface = "org.freedesktop.portal.Settings",
  default_service = "org.freedesktop.portal.Desktop",
  default_path = "/org/freedesktop/portal/desktop"
)]
trait Settings {
  fn read_one(&self, namespace: &str, key: &str) -> zbus::Result<OwnedVariant>;

  #[zbus(signal)]
  fn setting_changed(&self, namespace: &str, key: &str, value: Variant<'_>) -> zbus::Result<()>;
}

/// Starts a thread that sends whether the desktop asks for high contrast:
/// once when it knows, and again on every change.
///
/// Nothing is sent on a desktop without the portal or without the setting.
///
/// # Errors
///
/// Fails when the thread cannot be started.
pub fn watch(sender: Sender<bool>) -> Result<()> {
  // the thread is never joined. it ends with the process, or when the
  // receiving side is gone
  thread::Builder::new()
    .name("contrast".to_owned())
    .spawn(move || {
      // a desktop without a session bus, the portal or the setting has no
      // preference to follow, which is an ordinary state and leaves the
      // watermark as it is without the option
      let _ = zbus::block_on(follow(&sender));
    })
    .context("cannot start the contrast thread")?;
  Ok(())
}

async fn follow(sender: &Sender<bool>) -> zbus::Result<()> {
  let connection = zbus::Connection::session().await?;
  let settings = SettingsProxy::new(&connection).await?;
  // subscribed before the first read, so a change in between is not lost
  let mut changes = settings.receive_setting_changed().await?;

  let value = settings.read_one(NAMESPACE, KEY).await?;
  if sender.send(is_high(&value)).is_err() {
    return Ok(());
  }
  while let Some(change) = changes.next().await {
    let change = change.args()?;
    if change.namespace == NAMESPACE
      && change.key == KEY
      && sender.send(is_high(&change.value)).is_err()
    {
      break;
    }
  }
  Ok(())
}

/// Whether a value of the contrast preference asks for more contrast.
fn is_high(value: &Variant<'_>) -> bool {
  matches!(value, Variant::U32(HIGH))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn only_the_higher_setting_is_high() {
    assert!(is_high(&Variant::U32(1)));
    assert!(!is_high(&Variant::U32(0)));
    // a value of another type is not a contrast setting
    assert!(!is_high(&Variant::Bool(true)));
  }
}
