//! The "Activate Windows" watermark as an overlay above every window.

mod font;
mod output;
mod render;
mod shape;
mod text;
mod watermark;

// each platform has one backend, a module with a `run` that shows a `Spec`
// until the session ends
#[cfg(all(unix, not(target_os = "macos")))]
mod wayland;
#[cfg(all(unix, not(target_os = "macos")))]
use wayland as backend;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as backend;

#[cfg(not(unix))]
compile_error!("activated has no backend for this platform");

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, ValueEnum};

use crate::output::Wanted;
use crate::render::Spec;

/// Show the "Activate Windows" watermark over everything on screen
#[derive(Parser)]
#[command(version)]
struct Args {
  /// Set the first line
  #[arg(long, value_name = "TEXT", default_value = watermark::TITLE, allow_hyphen_values = true)]
  title: String,

  /// Set the second line
  #[arg(long, value_name = "TEXT", default_value = watermark::BODY, allow_hyphen_values = true)]
  body: String,

  /// Draw with this font file
  ///
  /// Without it the Segoe UI family is looked up among the system's fonts, and
  /// the system's default font is used when Segoe UI is not installed.
  #[arg(long, value_name = "PATH")]
  font: Option<PathBuf>,

  /// Pick the font with this number from a font file that holds several
  ///
  /// A collection such as a .ttc file counts its fonts from 0.
  #[arg(long, value_name = "N", default_value_t = 0, requires = "font")]
  font_index: u16,

  /// Show on the outputs with these names, such as DP-1,HDMI-A-1
  ///
  /// The name all stands for every output. Without the option the primary
  /// output is used where the system tells which one that is, and the first
  /// output elsewhere.
  #[arg(long, value_name = "NAMES", value_delimiter = ',')]
  output: Vec<String>,

  /// Draw fully opaque, as Windows does in high contrast mode
  ///
  /// With auto the system's contrast setting decides, where it has one.
  #[arg(long, value_enum, value_name = "MODE", default_value_t = HighContrast::Auto)]
  high_contrast: HighContrast,
}

#[derive(Clone, Copy, ValueEnum)]
enum HighContrast {
  Off,
  On,
  Auto,
}

impl HighContrast {
  /// The fixed choice, or `None` to follow the system.
  fn fixed(self) -> Option<bool> {
    match self {
      HighContrast::Off => Some(false),
      HighContrast::On => Some(true),
      HighContrast::Auto => None,
    }
  }
}

fn main() -> ExitCode {
  let args = Args::parse();
  let run = || {
    let font = font::resolve(args.font, args.font_index)?;
    if let Some(family) = &font.substitute {
      eprintln!(
        "activated: warning: font {} is not installed, drawing with {family}",
        font::FAMILY
      );
    }
    let spec = Spec {
      title: args.title,
      body: args.body,
      font_path: font.path,
      font_index: font.index,
    };
    backend::run(
      spec,
      Wanted::from_names(args.output),
      args.high_contrast.fixed(),
    )
  };
  match run() {
    Ok(()) => ExitCode::SUCCESS,
    Err(error) => {
      eprintln!("activated: {error:#}");
      ExitCode::FAILURE
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn text_may_start_with_a_hyphen() {
    let args = Args::try_parse_from(["activated", "--title", "- Activate -", "--body", "-x"])
      .expect("free text is taken as it is");
    assert_eq!(
      (args.title.as_str(), args.body.as_str()),
      ("- Activate -", "-x")
    );
  }
}
