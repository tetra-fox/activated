//! Finds the font file the watermark is drawn with.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use fontconfig::{FC_FAMILY, Fontconfig, Pattern};

/// Family Windows draws the English watermark in.
const FAMILY: &std::ffi::CStr = c"Segoe UI";

/// A face in a font file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFile {
  /// Path of the font file.
  pub path: PathBuf,
  /// Index of the face in the file.
  pub index: isize,
}

/// Returns the font to draw with: `path` when given, else Segoe UI from fontconfig.
///
/// # Errors
///
/// Fails when fontconfig cannot start or has no font of the Segoe UI family.
/// Fontconfig's substitute for a missing family is rejected, since a different
/// font changes every measurement.
pub fn resolve(path: Option<PathBuf>) -> Result<FontFile> {
  if let Some(path) = path {
    return Ok(FontFile { path, index: 0 });
  }
  let fontconfig = Fontconfig::new().context("fontconfig failed to start")?;
  let mut pattern = Pattern::new(&fontconfig)?;
  pattern.add_string(FC_FAMILY, FAMILY)?;
  let found = pattern.font_match()?;
  let family = found.get_string(FC_FAMILY)?;
  let wanted = FAMILY.to_str().expect("family name is ASCII");
  if family != wanted {
    bail!("font {wanted} is not installed (fontconfig offers {family}), pass --font PATH");
  }
  let path = PathBuf::from(found.filename()?);
  // a pattern without an index describes a single-face file
  let index = found.face_index().unwrap_or(0);
  Ok(FontFile {
    path,
    index: isize::try_from(index)?,
  })
}
