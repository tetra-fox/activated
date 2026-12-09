//! The "Activate Windows" watermark as an overlay above every window.

mod font;
mod output;
mod render;
mod text;
mod watermark;

// each platform has one backend, a module with a `run` that shows a `Spec`
// until the session ends
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
use wayland as backend;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as backend;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
compile_error!("activated has no backend for this platform");

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;

use crate::output::Wanted;
use crate::render::Spec;

/// Show the "Activate Windows" watermark over everything on screen
#[derive(Parser)]
#[command(version)]
struct Args {
  /// Set the first line
  #[arg(long, value_name = "TEXT", default_value = watermark::TITLE)]
  title: String,

  /// Set the second line
  #[arg(long, value_name = "TEXT", default_value = watermark::BODY)]
  body: String,

  /// Draw with this font file
  ///
  /// Without it the Segoe UI family is looked up among the system's fonts, and
  /// the system's default font is used when Segoe UI is not installed.
  #[arg(long, value_name = "PATH")]
  font: Option<PathBuf>,

  /// Show on the outputs with these names, such as DP-1,HDMI-A-1
  ///
  /// The name all stands for every output. Without the option the primary
  /// output is used where the system tells which one that is, and the first
  /// output elsewhere.
  #[arg(long, value_name = "NAMES", value_delimiter = ',')]
  output: Vec<String>,

  /// Draw fully opaque, as Windows does in high contrast mode
  #[arg(long)]
  high_contrast: bool,
}

fn main() -> ExitCode {
  let args = Args::parse();
  let run = || {
    let font = font::resolve(args.font)?;
    if let Some(family) = &font.substitute {
      eprintln!("activated: warning: font Segoe UI is not installed, drawing with {family}");
    }
    let spec = Spec {
      title: args.title,
      body: args.body,
      font_path: font.path,
      font_index: font.index,
      high_contrast: args.high_contrast,
    };
    backend::run(spec, Wanted::from_names(args.output))
  };
  match run() {
    Ok(()) => ExitCode::SUCCESS,
    Err(error) => {
      eprintln!("activated: {error:#}");
      ExitCode::FAILURE
    }
  }
}
