//! Font lookup through fontconfig.

use std::ffi::{CStr, CString};
use std::path::PathBuf;

use anyhow::{Context, Result};
use fontconfig::{FC_FAMILY, Fontconfig, Pattern};

use super::FontFile;

/// Generic family that names the system's default interface font.
const FALLBACK: &CStr = c"sans-serif";

/// Returns the installed font of `family`, or the default sans-serif font with
/// [`FontFile::substitute`] set when that family is not installed.
///
/// # Errors
///
/// Fails when fontconfig cannot start or has no font at all.
pub fn lookup(family: &str) -> Result<FontFile> {
  let fontconfig = Fontconfig::new().context("fontconfig failed to start")?;
  let wanted = CString::new(family).context("font family holds a NUL byte")?;
  let (font, found) = best_match(&fontconfig, &wanted)?;
  if found == family {
    return Ok(font);
  }
  // the closest match to a family that is not installed can be any font, an
  // Arabic one for instance. the generic family is the one the system set up
  let (font, found) = best_match(&fontconfig, FALLBACK)?;
  Ok(FontFile {
    substitute: Some(found),
    ..font
  })
}

/// Returns fontconfig's best match for `family` and the family it found.
fn best_match(fontconfig: &Fontconfig, family: &CStr) -> Result<(FontFile, String)> {
  let wanted = family.to_string_lossy();
  let mut pattern = Pattern::new(fontconfig).context("fontconfig cannot make a pattern")?;
  pattern
    .add_string(FC_FAMILY, family)
    .with_context(|| format!("fontconfig cannot ask for family {wanted}"))?;
  let found = pattern
    .font_match()
    .with_context(|| format!("no font found for family {wanted}"))?;
  let unreadable = || format!("cannot read the font found for family {wanted}");
  let path = PathBuf::from(found.filename().with_context(unreadable)?);
  // a pattern without an index describes a single-face file
  let index = found.face_index().unwrap_or(0);
  let font = FontFile {
    path,
    index: isize::try_from(index)?,
    substitute: None,
  };
  let family = found.get_string(FC_FAMILY).with_context(unreadable)?;
  Ok((font, family.to_owned()))
}
