//! Hyprland's default monitor, read over its control socket.
//!
//! Hyprland has no primary output. Its `cursor:default_monitor` option names
//! the monitor a session starts on, the closest setting it has.

use std::env;
use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::Deserialize;
use smithay_client_toolkit::reexports::calloop::channel::Sender;

use crate::output::Problem;

/// Socket that answers requests.
const CONTROL: &str = ".socket.sock";

/// Socket that Hyprland writes its events to, one to a line.
const EVENTS: &str = ".socket2.sock";

/// Start of the event line for a configuration that was read again.
const RELOADED: &str = "configreloaded>>";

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
  let Some(signature) = signature() else {
    return Ok(None);
  };
  let mut socket = connect(&signature, CONTROL)?;
  socket.set_read_timeout(Some(TIMEOUT))?;
  socket.set_write_timeout(Some(TIMEOUT))?;
  socket.write_all(REQUEST)?;
  let mut reply = String::new();
  socket.read_to_string(&mut reply)?;
  parse(&reply)
}

/// Starts a thread that sends the default monitor whenever Hyprland has read
/// its configuration again. Does nothing when the session is not Hyprland.
///
/// The event socket is connected before this returns, so a reload after a
/// later call of [`default_monitor`] is not missed.
///
/// # Errors
///
/// Fails when the thread cannot be started.
pub fn watch(sender: Sender<Option<String>>) -> Result<()> {
  let Some(signature) = signature() else {
    return Ok(());
  };
  let events = match connect(&signature, EVENTS) {
    Ok(events) => BufReader::new(events),
    Err(error) => {
      eprintln!("activated: warning: cannot follow Hyprland's default monitor: {error:#}");
      return Ok(());
    }
  };
  // the thread is never joined. it ends with the process, with Hyprland, or
  // when the receiving side is gone
  thread::Builder::new()
    .name("hyprland".to_owned())
    .spawn(move || {
      if let Err(error) = follow(events, &sender) {
        eprintln!("activated: warning: no longer following Hyprland's default monitor: {error:#}");
      }
    })
    .context("cannot start the Hyprland thread")?;
  Ok(())
}

/// Sends the default monitor after every reload that `events` tells of.
///
/// # Errors
///
/// Fails when the event socket cannot be read, which ends the following. A
/// query that fails is warned about and the next reload asks again.
fn follow(events: BufReader<UnixStream>, sender: &Sender<Option<String>>) -> Result<()> {
  let mut problem = Problem::default();
  // no timeout: events come whenever something happens
  for reload in reloads(events) {
    reload.context("cannot read Hyprland's events")?;
    let asked = default_monitor();
    let message = asked.as_ref().err().map(|error| format!("{error:#}"));
    if let Some(message) = problem.note(message) {
      eprintln!("activated: warning: cannot ask Hyprland for its default monitor: {message}");
    }
    if let Ok(name) = asked
      && sender.send(name).is_err()
    {
      break;
    }
  }
  Ok(())
}

/// Yields once for each event in `events` that says the configuration was
/// read again, and an error where `events` cannot be read.
///
/// Lines are read as bytes, since an event may carry a window title that is
/// not UTF-8.
fn reloads(events: impl BufRead) -> impl Iterator<Item = io::Result<()>> {
  events.split(b'\n').filter_map(|line| match line {
    Ok(line) => line.starts_with(RELOADED.as_bytes()).then_some(Ok(())),
    Err(error) => Some(Err(error)),
  })
}

/// The instance of Hyprland this session runs on, if it is one.
fn signature() -> Option<OsString> {
  env::var_os("HYPRLAND_INSTANCE_SIGNATURE")
}

fn connect(signature: &OsString, socket: &str) -> Result<UnixStream> {
  let runtime = env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
  let path = PathBuf::from(runtime)
    .join("hypr")
    .join(signature)
    .join(socket);
  UnixStream::connect(&path).with_context(|| format!("cannot connect to {}", path.display()))
}

fn parse(reply: &str) -> Result<Option<String>> {
  let reply: Reply =
    serde_json::from_str(reply).with_context(|| format!("unexpected reply {reply:?}"))?;
  Ok(reply.set.then_some(reply.value))
}

#[cfg(test)]
mod tests {
  use super::*;

  fn count(events: &[u8]) -> usize {
    reloads(events).map(Result::unwrap).count()
  }

  #[test]
  fn only_a_reload_event_asks_again() {
    assert_eq!(count(b"configreloaded>>\n"), 1);
    assert_eq!(count(b"monitoradded>>DP-2\n"), 0);
    assert_eq!(count(b"activewindow>>kitty,configreloaded>>\n"), 0);
  }

  #[test]
  fn a_line_that_is_not_utf8_is_skipped() {
    assert_eq!(count(b"windowtitle>>\xff\nconfigreloaded>>\n"), 1);
  }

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
