//! What the compositor tells about its primary output.
//!
//! No standard protocol names a primary output. KDE and COSMIC each have a
//! protocol of their own, and Hyprland has an option for the monitor a
//! session starts on. Their handlers fill this state in.

use cosmic_protocols::output_management::v1::client::zcosmic_output_head_v1::ZcosmicOutputHeadV1;
use cosmic_protocols::output_management::v1::client::zcosmic_output_manager_v1::ZcosmicOutputManagerV1;

use super::cosmic::Primary;
use super::kde::OutputOrder;

/// The primary output as each compositor that names one tells it.
#[derive(Debug, Default)]
pub struct Sources {
  /// KDE's ranking of outputs.
  pub order: OutputOrder,
  /// Extends output heads with COSMIC's primary flag. Only on COSMIC.
  pub head_extender: Option<ZcosmicOutputManagerV1>,
  /// The extension of each head, released with its head.
  pub head_extensions: Vec<ZcosmicOutputHeadV1>,
  /// The output COSMIC marks primary.
  pub heads: Primary,
  /// Hyprland's default monitor, when the option is set.
  pub default_monitor: Option<String>,
}

impl Sources {
  /// Output names, primary first. Empty when the compositor names none.
  ///
  /// A session runs on one compositor, so at most one source has anything.
  /// They are asked in a fixed order all the same: KDE, COSMIC, Hyprland.
  pub fn ranking(&self) -> &[String] {
    [
      self.order.names(),
      self.heads.names(),
      self.default_monitor.as_slice(),
    ]
    .into_iter()
    .find(|names| !names.is_empty())
    .unwrap_or_default()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_default_monitor_ranks_when_no_protocol_names_a_primary() {
    let mut sources = Sources::default();
    assert!(sources.ranking().is_empty());
    sources.default_monitor = Some("DP-2".to_owned());
    assert_eq!(sources.ranking(), ["DP-2"]);
  }

  #[test]
  fn a_marked_head_ranks_before_the_default_monitor() {
    let mut sources = Sources {
      default_monitor: Some("DP-2".to_owned()),
      ..Sources::default()
    };
    sources.heads.name(1, "DP-1".to_owned());
    sources.heads.primary(1, true);
    sources.heads.done();
    assert_eq!(sources.ranking(), ["DP-1"]);
  }
}
