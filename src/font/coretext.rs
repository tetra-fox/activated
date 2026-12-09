//! Font lookup through Core Text.

use std::path::Path;
use std::ptr;

use anyhow::{Context, Result, anyhow};
use freetype::Library;
use objc2_core_foundation::{CFString, CFURL};
use objc2_core_text::{CTFont, CTFontUIFontType, kCTFontURLAttribute};

use super::FontFile;

/// Size to open fonts at, where zero stands for Core Text's default. Only the
/// font's file is read.
const SIZE: f64 = 0.0;

/// Returns the installed font of `family`, or the system's interface font with
/// [`FontFile::substitute`] set when that family is not installed.
///
/// # Errors
///
/// Fails when the font found has no file, or the file cannot be read.
pub fn lookup(family: &str) -> Result<FontFile> {
  // SAFETY: a null matrix is the identity
  let font = unsafe { CTFont::with_name(&CFString::from_str(family), SIZE, ptr::null()) };
  // a family that is not installed gives the closest match, which can be any font
  if family_name(&font) == family {
    return file(&font);
  }
  // SAFETY: no language asks for the font of the user's own
  let font = unsafe { CTFont::new_ui_font_for_language(CTFontUIFontType::System, SIZE, None) }
    .context("system has no interface font")?;
  Ok(FontFile {
    substitute: Some(family_name(&font)),
    ..file(&font)?
  })
}

fn family_name(font: &CTFont) -> String {
  // SAFETY: the font is valid
  unsafe { font.family_name() }.to_string()
}

/// Returns the file `font` comes from and the index of its face in that file.
fn file(font: &CTFont) -> Result<FontFile> {
  let family = family_name(font);
  // SAFETY: the attribute is one of Core Text's own keys
  let url = unsafe { font.attribute(kCTFontURLAttribute) }
    .and_then(|url| url.downcast::<CFURL>().ok())
    .with_context(|| format!("font {family} has no file"))?;
  let path = url
    .to_file_path()
    .with_context(|| format!("font {family} is not in a local file"))?;
  // SAFETY: the font is valid
  let name = unsafe { font.post_script_name() }.to_string();
  let index = face_index(&path, &name)?;
  Ok(FontFile {
    path,
    index,
    substitute: None,
  })
}

/// Finds the face named `postscript_name` in the font file at `path`. Core
/// Text names the file of a font and not the place of the face in it.
fn face_index(path: &Path, postscript_name: &str) -> Result<isize> {
  let library = Library::init().context("freetype failed to start")?;
  let open = |index| {
    library
      .new_face(path, index)
      .with_context(|| format!("cannot open font {}", path.display()))
  };
  let faces = isize::from(open(0)?.num_faces());
  if faces == 1 {
    return Ok(0);
  }
  for index in 0..faces {
    if open(index)?.postscript_name().as_deref() == Some(postscript_name) {
      return Ok(index);
    }
  }
  Err(anyhow!(
    "font {} has no face named {postscript_name}",
    path.display()
  ))
}
