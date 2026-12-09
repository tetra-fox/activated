//! Choice of the outputs the watermark shows on.

/// Name that stands for every connected output.
const ALL: &str = "all";

/// The outputs the user asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wanted {
  /// The primary output only, as on Windows.
  Primary,
  /// The outputs with these names.
  Named(Vec<String>),
  /// Every connected output.
  All,
}

impl Wanted {
  /// Reads the names given on the command line. None is the primary output,
  /// and `all` among them is every output.
  pub fn from_names(names: Vec<String>) -> Wanted {
    if names.is_empty() {
      Wanted::Primary
    } else if names.iter().any(|name| name == ALL) {
      Wanted::All
    } else {
      Wanted::Named(names)
    }
  }
}

/// Returns the indices of the outputs to show on, in the order of `names`.
///
/// `names` holds the name of each connected output, in the order the system
/// lists them. `order` is the system's own ranking with the primary output
/// first, empty when it has none. Without one the first output listed stands
/// in for the primary.
pub fn pick(names: &[Option<&str>], order: &[String], wanted: &Wanted) -> Vec<usize> {
  let find = |name: &str| names.iter().position(|&candidate| candidate == Some(name));
  match wanted {
    Wanted::Primary => order
      .iter()
      .find_map(|name| find(name))
      .or(if names.is_empty() { None } else { Some(0) })
      .into_iter()
      .collect(),
    Wanted::Named(wanted) => (0..names.len())
      .filter(|&index| names[index].is_some_and(|name| wanted.iter().any(|w| w == name)))
      .collect(),
    Wanted::All => (0..names.len()).collect(),
  }
}

/// Tells the user which of the outputs they named are not connected.
pub fn warn_missing(names: &[Option<&str>], wanted: &Wanted) {
  let Wanted::Named(wanted) = wanted else {
    return;
  };
  for name in wanted {
    if !names.contains(&Some(name.as_str())) {
      eprintln!("activated: warning: output {name} is not connected, waiting for it");
    }
  }
}

/// The problem last reported for one output, so that a problem which repeats
/// with every event is printed once.
#[derive(Debug, Default)]
pub struct Problem(Option<String>);

impl Problem {
  /// Records how drawing went, as an error message or `None` for success.
  /// Returns the message when it is news.
  pub fn note(&mut self, message: Option<String>) -> Option<&str> {
    let news = message.is_some() && message != self.0;
    self.0 = message;
    if news { self.0.as_deref() } else { None }
  }

  /// Records how drawing on the output called `name` went, and prints a
  /// problem that is news as a warning.
  pub fn report<T>(&mut self, name: &str, result: &anyhow::Result<T>) {
    let message = result.as_ref().err().map(|error| format!("{error:#}"));
    if let Some(message) = self.note(message) {
      eprintln!("activated: warning: cannot draw on {name}: {message}");
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const NAMES: [Option<&str>; 3] = [Some("DP-3"), Some("DP-1"), None];

  fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
  }

  fn named(names: &[&str]) -> Wanted {
    Wanted::from_names(strings(names))
  }

  #[test]
  fn a_problem_is_news_once_until_it_changes_or_clears() {
    let mut problem = Problem::default();
    let mode = || Some("no current mode".to_owned());
    assert_eq!(problem.note(mode()), Some("no current mode"));
    assert_eq!(problem.note(mode()), None);
    assert_eq!(problem.note(Some("no font".to_owned())), Some("no font"));
    assert_eq!(problem.note(None), None);
    assert_eq!(problem.note(mode()), Some("no current mode"));
  }

  #[test]
  fn no_name_is_the_primary_and_all_is_every_output() {
    assert_eq!(named(&[]), Wanted::Primary);
    assert_eq!(named(&["all"]), Wanted::All);
    assert_eq!(named(&["DP-1", "all"]), Wanted::All);
    assert_eq!(named(&["DP-1"]), Wanted::Named(strings(&["DP-1"])));
  }

  #[test]
  fn named_outputs_win_over_the_ranking() {
    assert_eq!(pick(&NAMES, &strings(&["DP-3"]), &named(&["DP-1"])), [1]);
  }

  #[test]
  fn several_named_outputs_are_all_picked() {
    assert_eq!(pick(&NAMES, &[], &named(&["DP-1", "DP-3"])), [0, 1]);
  }

  #[test]
  fn a_missing_named_output_is_not_replaced() {
    assert!(pick(&NAMES, &strings(&["DP-3"]), &named(&["HDMI-A-1"])).is_empty());
    assert_eq!(pick(&NAMES, &[], &named(&["HDMI-A-1", "DP-1"])), [1]);
  }

  #[test]
  fn all_picks_outputs_without_a_name_too() {
    assert_eq!(pick(&NAMES, &[], &Wanted::All), [0, 1, 2]);
  }

  #[test]
  fn the_first_ranked_output_that_exists_is_primary() {
    let order = strings(&["HDMI-A-1", "DP-1", "DP-3"]);
    assert_eq!(pick(&NAMES, &order, &Wanted::Primary), [1]);
  }

  #[test]
  fn without_a_ranking_the_first_listed_output_is_primary() {
    assert_eq!(pick(&NAMES, &[], &Wanted::Primary), [0]);
    assert!(pick(&[], &[], &Wanted::Primary).is_empty());
  }
}
