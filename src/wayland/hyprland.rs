//! Hyprland's default monitor, read over its control socket.
//!
//! Hyprland has no primary output. Its `cursor:default_monitor` option names
//! the monitor a session starts on, the closest setting it has.

use std::env;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;

/// Request for the option as JSON.
const REQUEST: &[u8] = b"j/getoption cursor:default_monitor";

/// How long a reply may take. The socket is local and answers at once.
const TIMEOUT: Duration = Duration::from_secs(1);

/// Hyprland's reply to a `getoption` request for a string option.
#[derive(Deserialize)]
struct Reply {
  #[serde(rename = "str")]
  value: String,
  set: bool,
}

/// Returns the name of the default monitor, or `None` when the session is not
/// Hyprland or the option is unset.
///
/// # Errors
///
/// Fails when the session is Hyprland and its socket cannot be reached or
/// replies with something other than the option.
pub fn default_monitor() -> Result<Option<String>> {
  let Some(signature) = env::var_os("HYPRLAND_INSTANCE_SIGNATURE") else {
    return Ok(None);
  };
  let runtime = env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
  let path = PathBuf::from(runtime)
    .join("hypr")
    .join(signature)
    .join(".socket.sock");

  let mut socket =
    UnixStream::connect(&path).with_context(|| format!("cannot connect to {}", path.display()))?;
  socket.set_read_timeout(Some(TIMEOUT))?;
  socket.set_write_timeout(Some(TIMEOUT))?;
  socket.write_all(REQUEST)?;
  let mut reply = String::new();
  socket.read_to_string(&mut reply)?;
  parse(&reply)
}

fn parse(reply: &str) -> Result<Option<String>> {
  let reply: Reply =
    serde_json::from_str(reply).with_context(|| format!("unexpected reply {reply:?}"))?;
  Ok(reply.set.then_some(reply.value))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_set_option_names_the_monitor() {
    let reply = r#"{"option": "cursor:default_monitor", "str": "DP-1", "set": true }"#;
    assert_eq!(parse(reply).unwrap(), Some("DP-1".to_owned()));
  }

  #[test]
  fn an_unset_option_is_no_monitor() {
    let reply = r#"{"option": "cursor:default_monitor", "str": "[[EMPTY]]", "set": false }"#;
    assert_eq!(parse(reply).unwrap(), None);
  }

  #[test]
  fn another_reply_is_an_error() {
    assert!(parse("no such option").is_err());
  }
}
