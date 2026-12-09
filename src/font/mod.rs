//! Finds the font file the watermark is drawn with.

// each platform has one module that looks fonts up in its font system
#[cfg(all(unix, not(target_os = "macos")))]
mod fontconfig;
#[cfg(all(unix, not(target_os = "macos")))]
use fontconfig as system;
#[cfg(target_os = "macos")]
mod coretext;
#[cfg(target_os = "macos")]
use coretext as system;

use std::path::PathBuf;

use anyhow::Result;

/// Family Windows draws the English watermark in.
pub const FAMILY: &str = "Segoe UI";

/// A face in a font file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFile {
  /// Path of the font file.
  pub path: PathBuf,
  /// Index of the face in the file as FreeType takes it, which may select a
  /// named instance of a variable font.
  pub index: isize,
  /// Family of the font drawn with, when Segoe UI is not installed.
  pub substitute: Option<String>,
}

/// Returns the font to draw with: the font numbered `index` in the file at
/// `path` when a path is given, else Segoe UI from the system's fonts.
///
/// # Errors
///
/// Fails when the system's fonts cannot be searched or hold no font at all.
/// Without Segoe UI the result is the system's default font, named
/// in [`FontFile::substitute`].
pub fn resolve(path: Option<PathBuf>, index: u16) -> Result<FontFile> {
  match path {
    Some(path) => Ok(FontFile {
      path,
      index: isize::try_from(index)?,
      substitute: None,
    }),
    None => system::lookup(FAMILY),
  }
}
