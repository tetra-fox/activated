//! Text measuring and drawing with FreeType, set up to match GDI ClearType.

use std::borrow::Borrow;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use freetype::bitmap::PixelMode;
use freetype::face::LoadFlag;
use freetype::{Face, Library, RenderMode};

use crate::shape::{Advance, Glyph};
use crate::watermark::blend::RGB_BYTES_PER_PIXEL;

/// Subpixels per pixel in a FreeType LCD bitmap, one per colour channel.
const SUBPIXELS: usize = 3;

/// The bytes of a font file, which the face reads its glyphs from.
#[derive(Clone)]
struct Bytes(Arc<Vec<u8>>);

impl Borrow<[u8]> for Bytes {
  fn borrow(&self) -> &[u8] {
    &self.0
  }
}

/// A face at one pixel size.
pub struct Font {
  face: Face<Bytes>,
  /// Pixels in one em.
  pixel_height: i32,
  /// Font units in one em.
  units_per_em: i32,
  ascent: i32,
  row_height: i32,
}

impl Font {
  /// Opens face `index` in the bytes of a font file with an em of
  /// `pixel_height` pixels, which is `units_per_em` font units.
  ///
  /// # Errors
  ///
  /// Fails when the bytes are not a font FreeType can scale to that size.
  pub fn open(
    library: &Library,
    bytes: &Arc<Vec<u8>>,
    index: isize,
    pixel_height: i32,
    units_per_em: i32,
  ) -> Result<Font> {
    let face = library
      .new_memory_face2(Bytes(Arc::clone(bytes)), index)
      .with_context(|| format!("cannot open font {index} of the file"))?;
    face
      .set_pixel_sizes(0, u32::try_from(pixel_height)?)
      .with_context(|| format!("cannot size the font to {pixel_height} px"))?;
    let metrics = face.size_metrics().context("font has no size metrics")?;
    // 26.6 fixed point, already rounded to whole pixels for hinted TrueType
    let ascent = i32::try_from(metrics.ascender >> 6)?;
    let descent = i32::try_from(-metrics.descender >> 6)?;
    Ok(Font {
      face,
      pixel_height,
      units_per_em,
      ascent,
      row_height: ascent + descent,
    })
  }

  /// Height of a row of text in pixels: ascent plus descent, GDI's `tmHeight`.
  pub fn row_height(&self) -> i32 {
    self.row_height
  }

  /// Returns the advance of `glyph` in pixels.
  ///
  /// # Errors
  ///
  /// Fails when FreeType cannot load the glyph.
  pub fn advance(&self, glyph: &Glyph) -> Result<i32> {
    match glyph.advance {
      // GDI ClearType keeps the advances of fully hinted aliased text. FreeType
      // hints horizontally only for the mono target, so that load gives them
      Advance::Own => {
        self.load(glyph.id, LoadFlag::TARGET_MONO)?;
        Ok(i32::try_from(self.face.glyph().advance().x >> 6)?)
      }
      Advance::Units(units) => Ok(self.pixels(units)),
    }
  }

  /// Converts font units to pixels, rounding to the nearest.
  fn pixels(&self, units: i32) -> i32 {
    crate::watermark::units::mul_div(units, self.pixel_height, self.units_per_em)
  }

  /// Loads the outline of glyph `id`. An embedded bitmap strike at this size
  /// would replace it, with the strike's own advance and no subpixel coverage.
  fn load(&self, id: u32, target: LoadFlag) -> Result<()> {
    self
      .face
      .load_glyph(id, target | LoadFlag::NO_BITMAP)
      .with_context(|| format!("cannot load glyph {id}"))
  }

  /// Draws `glyphs` in black onto `rgb`, the first with its pen at `left` and
  /// the top of the row at `top`.
  ///
  /// `rgb` holds rows of `width` pixels of [`RGB_BYTES_PER_PIXEL`] bytes each,
  /// red first. Glyph parts outside the buffer are clipped.
  ///
  /// # Errors
  ///
  /// Fails when FreeType cannot load or render a glyph as an LCD bitmap.
  pub fn draw(
    &self,
    glyphs: &[Glyph],
    rgb: &mut [u8],
    width: usize,
    left: i32,
    top: i32,
  ) -> Result<()> {
    let mut pen = left;
    for shaped in glyphs {
      let advance = self.advance(shaped)?;
      self.load(shaped.id, LoadFlag::TARGET_LCD)?;
      let glyph = self.face.glyph();
      glyph
        .render_glyph(RenderMode::Lcd)
        .with_context(|| format!("cannot render glyph {}", shaped.id))?;
      let bitmap = glyph.bitmap();
      // a glyph without area in either direction has no buffer and no pitch
      if bitmap.rows() > 0 && bitmap.width() > 0 {
        ensure!(
          matches!(bitmap.pixel_mode()?, PixelMode::Lcd),
          "glyph {} is not an outline",
          shaped.id
        );
        let left = pen + self.pixels(shaped.offset.0) + glyph.bitmap_left();
        let baseline = top + self.ascent - self.pixels(shaped.offset.1);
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
  let glyph_width = usize::try_from(glyph.width())? / SUBPIXELS;
  let height = rgb.len() / (width * RGB_BYTES_PER_PIXEL);
  for (row, coverage) in glyph.buffer().chunks_exact(pitch).enumerate() {
    let Some(y) = offset(top, row).filter(|&y| y < height) else {
      continue;
    };
    for column in 0..glyph_width {
      let Some(x) = offset(left, column).filter(|&x| x < width) else {
        continue;
      };
      let pixel = &mut rgb[(y * width + x) * RGB_BYTES_PER_PIXEL..][..RGB_BYTES_PER_PIXEL];
      let coverage = &coverage[column * SUBPIXELS..][..SUBPIXELS];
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
