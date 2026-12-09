//! Text measuring and drawing with FreeType, set up to match GDI ClearType.

use std::path::Path;

use anyhow::{Context, Result, ensure};
use freetype::bitmap::PixelMode;
use freetype::face::LoadFlag;
use freetype::{Face, Library, RenderMode};

/// Subpixels per pixel in a FreeType LCD bitmap, and bytes per pixel drawn.
const CHANNELS: usize = 3;

/// A face at one pixel size.
pub struct Font {
  face: Face,
  ascent: i32,
  row_height: i32,
}

impl Font {
  /// Opens face `index` of the font file at `path` with an em of `pixel_height` pixels.
  ///
  /// # Errors
  ///
  /// Fails when the file is not a font FreeType can scale to that size.
  pub fn open(library: &Library, path: &Path, index: isize, pixel_height: i32) -> Result<Font> {
    let face = library
      .new_face(path, index)
      .with_context(|| format!("cannot open font {}", path.display()))?;
    face
      .set_pixel_sizes(0, u32::try_from(pixel_height)?)
      .with_context(|| format!("cannot size font {} to {pixel_height} px", path.display()))?;
    let metrics = face.size_metrics().context("font has no size metrics")?;
    // 26.6 fixed point, already rounded to whole pixels for hinted TrueType
    let ascent = i32::try_from(metrics.ascender >> 6)?;
    let descent = i32::try_from(-metrics.descender >> 6)?;
    Ok(Font {
      face,
      ascent,
      row_height: ascent + descent,
    })
  }

  /// Height of a row of text in pixels: ascent plus descent, GDI's `tmHeight`.
  pub fn row_height(&self) -> i32 {
    self.row_height
  }

  /// Returns the advance of each `char` of `text` in pixels.
  ///
  /// # Errors
  ///
  /// Fails when FreeType cannot load a glyph.
  pub fn advances(&self, text: &str) -> Result<Vec<i32>> {
    text.chars().map(|char| self.advance(char)).collect()
  }

  /// GDI ClearType keeps the advances of fully hinted aliased text. FreeType
  /// hints horizontally only for the mono target, so that load gives them.
  fn advance(&self, char: char) -> Result<i32> {
    self.load(char, LoadFlag::TARGET_MONO)?;
    Ok(i32::try_from(self.face.glyph().advance().x >> 6)?)
  }

  /// Loads the outline of `char`. An embedded bitmap strike at this size would
  /// replace it, with the strike's own advance and no subpixel coverage.
  fn load(&self, char: char, target: LoadFlag) -> Result<()> {
    self
      .face
      .load_char(char as usize, target | LoadFlag::NO_BITMAP)
      .with_context(|| format!("cannot load glyph of {char:?}"))
  }

  /// Draws `text` in black onto `rgb` with its top-left corner at (0, `top`).
  ///
  /// `rgb` holds rows of `width` pixels of 3 bytes each, red first. Glyph parts
  /// outside the buffer are clipped.
  ///
  /// # Errors
  ///
  /// Fails when FreeType cannot load or render a glyph as an LCD bitmap.
  pub fn draw(&self, text: &str, rgb: &mut [u8], width: usize, top: i32) -> Result<()> {
    let mut pen = 0;
    for char in text.chars() {
      let advance = self.advance(char)?;
      self.load(char, LoadFlag::TARGET_LCD)?;
      let glyph = self.face.glyph();
      glyph
        .render_glyph(RenderMode::Lcd)
        .with_context(|| format!("cannot render glyph of {char:?}"))?;
      let bitmap = glyph.bitmap();
      // a glyph without area in either direction has no buffer and no pitch
      if bitmap.rows() > 0 && bitmap.width() > 0 {
        ensure!(
          matches!(bitmap.pixel_mode()?, PixelMode::Lcd),
          "glyph of {char:?} is not an outline"
        );
        let left = pen + glyph.bitmap_left();
        let baseline = top + self.ascent;
        darken(rgb, width, left, baseline - glyph.bitmap_top(), &bitmap)?;
      }
      pen += advance;
    }
    Ok(())
  }
}

/// Multiplies the pixels of `rgb` under `glyph` by one minus its coverage.
fn darken(
  rgb: &mut [u8],
  width: usize,
  left: i32,
  top: i32,
  glyph: &freetype::Bitmap,
) -> Result<()> {
  let pitch = usize::try_from(glyph.pitch().unsigned_abs())?;
  let glyph_width = usize::try_from(glyph.width())? / CHANNELS;
  let height = rgb.len() / (width * CHANNELS);
  for (row, coverage) in glyph.buffer().chunks_exact(pitch).enumerate() {
    let Some(y) = offset(top, row).filter(|&y| y < height) else {
      continue;
    };
    for column in 0..glyph_width {
      let Some(x) = offset(left, column).filter(|&x| x < width) else {
        continue;
      };
      let pixel = &mut rgb[(y * width + x) * CHANNELS..][..CHANNELS];
      let coverage = &coverage[column * CHANNELS..][..CHANNELS];
      for (value, &coverage) in pixel.iter_mut().zip(coverage) {
        let kept = u32::from(*value) * u32::from(u8::MAX - coverage) / 255;
        *value = u8::try_from(kept).expect("product of fractions fits");
      }
    }
  }
  Ok(())
}

/// Returns `origin + index` when it is not negative.
fn offset(origin: i32, index: usize) -> Option<usize> {
  usize::try_from(i64::from(origin) + i64::try_from(index).ok()?).ok()
}
