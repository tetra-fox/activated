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

/// Errors a desktop answers with when it has no contrast preference to give:
/// no portal on the bus, a portal without settings, one too old for
/// `ReadOne`, or one that does not know the key.
const NO_SETTING: [&str; 6] = [
  "org.freedesktop.DBus.Error.ServiceUnknown",
  "org.freedesktop.DBus.Error.NameHasNoOwner",
  "org.freedesktop.DBus.Error.UnknownObject",
  "org.freedesktop.DBus.Error.UnknownInterface",
  "org.freedesktop.DBus.Error.UnknownMethod",
  "org.freedesktop.portal.Error.NotFound",
];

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
/// Nothing is sent on a desktop without a session bus, the portal or the
/// setting, which leaves the watermark as it is without the option. Any other
/// failure is printed as a warning.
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
      if let Err(error) = zbus::block_on(follow(&sender)) {
        eprintln!("activated: warning: cannot follow the desktop's contrast setting: {error}");
      }
    })
    .context("cannot start the contrast thread")?;
  Ok(())
}

async fn follow(sender: &Sender<bool>) -> zbus::Result<()> {
  // a session without a bus has no desktop settings, an ordinary state
  let Ok(connection) = zbus::Connection::session().await else {
    return Ok(());
  };
  let settings = SettingsProxy::new(&connection).await?;
  // subscribed before the first read, so a change in between is not lost
  let mut changes = settings.receive_setting_changed().await?;

  let value = match settings.read_one(NAMESPACE, KEY).await {
    Ok(value) => value,
    Err(error) if has_no_setting(&error) => return Ok(()),
    Err(error) => return Err(error),
  };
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

/// Whether `error` says that the desktop has no contrast preference.
fn has_no_setting(error: &zbus::Error) -> bool {
  matches!(error, zbus::Error::MethodError(name, ..) if NO_SETTING.contains(&name.as_str()))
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
