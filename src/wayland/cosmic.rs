//! COSMIC's primary output.
//!
//! COSMIC marks one output as primary for Xwayland and reports it per head
//! through `zcosmic_output_head_v1`, an extension of the wlr output heads.

/// One output head, by the protocol id of its `zwlr_output_head_v1`.
#[derive(Debug)]
struct Head {
  id: u32,
  name: Option<String>,
  primary: bool,
}

/// The primary output by name, as last completed by the compositor.
#[derive(Debug, Default)]
pub struct Primary {
  heads: Vec<Head>,
  current: Vec<String>,
}

impl Primary {
  /// Records the name of head `id`.
  pub fn name(&mut self, id: u32, name: String) {
    self.head(id).name = Some(name);
  }

  /// Records whether head `id` is the primary one.
  pub fn primary(&mut self, id: u32, primary: bool) {
    self.head(id).primary = primary;
  }

  /// Forgets head `id`, which the compositor removed.
  pub fn removed(&mut self, id: u32) {
    self.heads.retain(|head| head.id != id);
  }

  /// Applies the changes since the last call. Returns whether the primary
  /// output changed.
  pub fn done(&mut self) -> bool {
    let pending: Vec<String> = self
      .heads
      .iter()
      .filter(|head| head.primary)
      .filter_map(|head| head.name.clone())
      .collect();
    let changed = pending != self.current;
    self.current = pending;
    changed
  }

  /// Name of the primary output. Empty when the compositor marked none.
  pub fn names(&self) -> &[String] {
    &self.current
  }

  fn head(&mut self, id: u32) -> &mut Head {
    let index = self
      .heads
      .iter()
      .position(|head| head.id == id)
      .unwrap_or_else(|| {
        self.heads.push(Head {
          id,
          name: None,
          primary: false,
        });
        self.heads.len() - 1
      });
    &mut self.heads[index]
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn two_heads() -> Primary {
    let mut primary = Primary::default();
    primary.name(1, "DP-1".to_owned());
    primary.name(2, "DP-2".to_owned());
    primary
  }

  #[test]
  fn the_marked_head_applies_when_done() {
    let mut primary = two_heads();
    primary.primary(2, true);
    assert!(primary.names().is_empty());
    assert!(primary.done());
    assert_eq!(primary.names(), ["DP-2"]);
  }

  #[test]
  fn no_marked_head_is_no_primary() {
    let mut primary = two_heads();
    primary.primary(1, false);
    assert!(!primary.done());
    assert!(primary.names().is_empty());
  }

  #[test]
  fn the_mark_moves_between_heads() {
    let mut primary = two_heads();
    primary.primary(1, true);
    primary.done();
    primary.primary(1, false);
    primary.primary(2, true);
    assert!(primary.done());
    assert_eq!(primary.names(), ["DP-2"]);
  }

  #[test]
  fn a_removed_primary_head_leaves_none() {
    let mut primary = two_heads();
    primary.primary(1, true);
    primary.done();
    primary.removed(1);
    assert!(primary.done());
    assert!(primary.names().is_empty());
  }
}
