//! KDE's output ranking, the only compositor-specific protocol in use.
//!
//! No standard protocol tells which output is primary. KWin sends its ranking
//! through `kde_output_order_v1`, primary first.

use wayland_protocols_plasma::output_order::v1::client::kde_output_order_v1::Event;

/// The ranking of outputs by name, as last completed by the compositor.
#[derive(Debug, Default)]
pub struct OutputOrder {
  pending: Vec<String>,
  current: Vec<String>,
}

impl OutputOrder {
  /// Takes one event. Returns whether the ranking changed.
  pub fn handle(&mut self, event: Event) -> bool {
    match event {
      Event::Output { output_name } => {
        self.pending.push(output_name);
        false
      }
      Event::Done => {
        let pending = std::mem::take(&mut self.pending);
        let changed = pending != self.current;
        self.current = pending;
        changed
      }
      // the protocol is at version 1 and has no other events
      _ => false,
    }
  }

  /// Output names, primary first. Empty when the compositor sent no ranking.
  pub fn names(&self) -> &[String] {
    &self.current
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn output(name: &str) -> Event {
    Event::Output {
      output_name: name.to_owned(),
    }
  }

  #[test]
  fn a_ranking_applies_when_done() {
    let mut order = OutputOrder::default();
    assert!(!order.handle(output("DP-1")));
    assert!(order.names().is_empty());
    assert!(order.handle(Event::Done));
    assert_eq!(order.names(), ["DP-1"]);
  }

  #[test]
  fn a_new_list_replaces_the_old_one() {
    let mut order = OutputOrder::default();
    order.handle(output("DP-1"));
    order.handle(Event::Done);
    order.handle(output("DP-3"));
    order.handle(output("DP-1"));
    assert!(order.handle(Event::Done));
    assert_eq!(order.names(), ["DP-3", "DP-1"]);
  }

  #[test]
  fn the_same_list_again_is_no_change() {
    let mut order = OutputOrder::default();
    order.handle(output("DP-1"));
    order.handle(Event::Done);
    order.handle(output("DP-1"));
    assert!(!order.handle(Event::Done));
  }
}
