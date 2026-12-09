//! Finds the font file the watermark is drawn with.

use std::path::PathBuf;

use anyhow::{Context, Result};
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
  /// Family of the font drawn with, when Segoe UI is not installed.
  pub substitute: Option<String>,
}

/// Generic family that names the system's default interface font.
const FALLBACK: &std::ffi::CStr = c"sans-serif";

/// Returns the font to draw with: `path` when given, else Segoe UI from fontconfig.
///
/// # Errors
///
/// Fails when fontconfig cannot start or has no font at all. Without Segoe UI
/// the result is the default sans-serif font, named in [`FontFile::substitute`].
pub fn resolve(path: Option<PathBuf>) -> Result<FontFile> {
  if let Some(path) = path {
    return Ok(FontFile {
      path,
      index: 0,
      substitute: None,
    });
  }
  let fontconfig = Fontconfig::new().context("fontconfig failed to start")?;
  let (font, family) = best_match(&fontconfig, FAMILY)?;
  if family == FAMILY.to_str().expect("family name is ASCII") {
    return Ok(font);
  }
  // the closest match to a family that is not installed can be any font, an
  // Arabic one for instance. the generic family is the one the system set up
  let (font, family) = best_match(&fontconfig, FALLBACK)?;
  Ok(FontFile {
    substitute: Some(family),
    ..font
  })
}

/// Returns fontconfig's best match for `family` and the family it found.
fn best_match(fontconfig: &Fontconfig, family: &std::ffi::CStr) -> Result<(FontFile, String)> {
  let mut pattern = Pattern::new(fontconfig)?;
  pattern.add_string(FC_FAMILY, family)?;
  let found = pattern.font_match()?;
  let path = PathBuf::from(found.filename()?);
  // a pattern without an index describes a single-face file
  let index = found.face_index().unwrap_or(0);
  let font = FontFile {
    path,
    index: isize::try_from(index)?,
    substitute: None,
  };
  Ok((font, found.get_string(FC_FAMILY)?.to_owned()))
}
