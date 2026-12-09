//! Choice of the output the watermark shows on.

/// Returns the index of the output to show on, or `None` when it is absent.
///
/// `names` holds the name of each connected output, in the order the system
/// lists them. `order` is the system's own ranking with the primary output
/// first, empty when it has none. `wanted` is the name the user asked for and
/// wins over both.
pub fn pick(names: &[Option<&str>], order: &[String], wanted: Option<&str>) -> Option<usize> {
  let find = |name: &str| names.iter().position(|&candidate| candidate == Some(name));
  match wanted {
    Some(wanted) => find(wanted),
    None => order
      .iter()
      .find_map(|name| find(name))
      .or(if names.is_empty() { None } else { Some(0) }),
  }
}

/// Tells the user that the output they asked for is not there yet.
pub fn warn_missing(wanted: &str) {
  eprintln!("activated: output {wanted} is not connected, waiting for it");
}

#[cfg(test)]
mod tests {
  use super::*;

  const NAMES: [Option<&str>; 3] = [Some("DP-3"), Some("DP-1"), None];

  fn order(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
  }

  #[test]
  fn the_requested_output_wins() {
    assert_eq!(pick(&NAMES, &order(&["DP-3"]), Some("DP-1")), Some(1));
  }

  #[test]
  fn a_missing_requested_output_is_not_replaced() {
    assert_eq!(pick(&NAMES, &order(&["DP-3"]), Some("HDMI-A-1")), None);
  }

  #[test]
  fn the_first_ranked_output_that_exists_is_primary() {
    assert_eq!(
      pick(&NAMES, &order(&["HDMI-A-1", "DP-1", "DP-3"]), None),
      Some(1)
    );
  }

  #[test]
  fn without_a_ranking_the_first_advertised_output_is_used() {
    assert_eq!(pick(&NAMES, &[], None), Some(0));
    assert_eq!(pick(&[], &[], None), None);
  }
}
