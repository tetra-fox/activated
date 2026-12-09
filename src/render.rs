//! Renders the watermark bitmap the way Windows does, for any backend.

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use freetype::Library;

use crate::shape::{self, Shaper, Text};
use crate::text::Font;
use crate::watermark::blend::{Bitmap, RGB_BYTES_PER_PIXEL};
use crate::watermark::layout::{self, Block};
use crate::watermark::position::{self, Work};
use crate::watermark::units::Scale;
use crate::watermark::{
  BODY_POINTS, OPACITY, OPACITY_HIGH_CONTRAST, TITLE_POINTS, WRAP_DIVISOR, units,
};

/// What to draw.
#[derive(Debug, Clone)]
pub struct Spec {
  /// First line.
  pub title: String,
  /// Second line.
  pub body: String,
  /// Font file of both lines.
  pub font_path: PathBuf,
  /// Index of the face in the font file as FreeType takes it, which may
  /// select a named instance of a variable font.
  pub font_index: isize,
}

/// The screen a watermark is fitted to, in the terms Windows measures it in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
  /// Scale of the screen.
  pub scale: Scale,
  /// Width of the screen in physical pixels.
  pub width: i32,
  /// The part of the screen that panels leave free.
  pub work: Work,
}

/// A rendered watermark and where it goes.
pub struct Frame<'a> {
  /// The image.
  pub bitmap: &'a Bitmap,
  /// Width and height of the image in physical pixels.
  pub size: (i32, i32),
  /// Top-left corner of the image in physical pixels, from the point the
  /// edges of the work area are measured from.
  pub origin: (i32, i32),
}

impl Frame<'_> {
  /// Whether the image has no pixels, as with two empty lines.
  pub fn is_empty(&self) -> bool {
    self.size.0 == 0 || self.size.1 == 0
  }
}

/// A text measured and wrapped in its font.
struct Paragraph<'a> {
  text: Text<'a>,
  font: Font,
  block: Block,
}

/// A bitmap and the inputs it was rendered for.
struct Rendered {
  dpi: i32,
  screen_width: i32,
  high_contrast: bool,
  bitmap: Bitmap,
}

/// The last bitmap rendered for one screen, kept so that it is rendered again
/// only when that screen changes.
#[derive(Default)]
pub struct Slot(Option<Rendered>);

/// Renders one spec for any screen.
pub struct Renderer {
  spec: Spec,
  library: Library,
  /// The font file, read once so that it may go away afterwards.
  font: Arc<Vec<u8>>,
  shaper: Shaper,
  /// Whether to draw fully opaque, as Windows does in high contrast mode.
  high_contrast: bool,
  /// Whether the text runs right to left, which mirrors the watermark.
  rtl: bool,
}

impl Renderer {
  /// Reads the font of `spec`.
  ///
  /// # Errors
  ///
  /// Fails when the font file cannot be read or is not a usable font.
  pub fn new(spec: Spec, high_contrast: bool) -> Result<Renderer> {
    let path = &spec.font_path;
    let font = std::fs::read(path)
      .map(Arc::new)
      .with_context(|| format!("cannot read font {}", path.display()))?;
    let unusable = || format!("cannot use font {}", path.display());
    let library = Library::init().context("freetype failed to start")?;
    let shaper = Shaper::new(Arc::clone(&font), spec.font_index).with_context(unusable)?;
    // opened once here, so a file FreeType cannot use is an error at startup
    // and not at the first frame
    let title = units::pixel_height(TITLE_POINTS, units::dpi(Scale::ONE));
    Font::open(
      &library,
      &font,
      spec.font_index,
      title,
      shaper.units_per_em(),
    )
    .with_context(unusable)?;
    Ok(Renderer {
      rtl: shape::is_rtl(&spec.title, &spec.body),
      spec,
      library,
      font,
      shaper,
      high_contrast,
    })
  }

  /// Turns high contrast on or off. Returns whether that changed anything,
  /// in which case every screen needs its frame again.
  pub fn set_high_contrast(&mut self, high_contrast: bool) -> bool {
    let changed = self.high_contrast != high_contrast;
    self.high_contrast = high_contrast;
    changed
  }

  /// Returns the watermark for `target` and its place there, as Windows
  /// sizes and places it. `slot` is the one of that screen.
  ///
  /// # Errors
  ///
  /// Fails when the font cannot be opened or a glyph cannot be drawn.
  pub fn frame<'a>(&self, slot: &'a mut Slot, target: &Target) -> Result<Frame<'a>> {
    let dpi = units::dpi(target.scale);
    let bitmap = self.bitmap(slot, dpi, target.width)?;
    let size = (
      i32::try_from(bitmap.width())?,
      i32::try_from(bitmap.height())?,
    );
    Ok(Frame {
      bitmap,
      size,
      origin: position::origin(target.work, size, self.rtl),
    })
  }

  /// Returns the bitmap for a screen `screen_width` physical pixels wide at `dpi`.
  fn bitmap<'a>(&self, slot: &'a mut Slot, dpi: i32, screen_width: i32) -> Result<&'a Bitmap> {
    let rendered = match slot.0.take() {
      Some(rendered)
        if rendered.dpi == dpi
          && rendered.screen_width == screen_width
          && rendered.high_contrast == self.high_contrast =>
      {
        rendered
      }
      _ => Rendered {
        dpi,
        screen_width,
        high_contrast: self.high_contrast,
        bitmap: self.render(dpi, screen_width)?,
      },
    };
    Ok(&slot.0.insert(rendered).bitmap)
  }

  /// Renders for a screen `screen_width` physical pixels wide at `dpi`.
  fn render(&self, dpi: i32, screen_width: i32) -> Result<Bitmap> {
    let (spec, rtl) = (&self.spec, self.rtl);
    let max_width = screen_width / WRAP_DIVISOR;
    let measure = |text, points| -> Result<Paragraph> {
      let font = Font::open(
        &self.library,
        &self.font,
        spec.font_index,
        units::pixel_height(points, dpi),
        self.shaper.units_per_em(),
      )?;
      let shaped = self.shaper.text(text, rtl);
      let advances = shaped.advances(|glyph| font.advance(glyph))?;
      let block = layout::wrap(text, &advances, font.row_height(), max_width);
      Ok(Paragraph {
        text: shaped,
        font,
        block,
      })
    };
    let title = measure(&spec.title, TITLE_POINTS)?;
    let body = measure(&spec.body, BODY_POINTS)?;

    let stack = layout::stack(&title.block, &body.block, rtl);
    let mut bitmap = Bitmap::new(
      usize::try_from(stack.width)?,
      usize::try_from(stack.height)?,
    );
    blend(&mut bitmap, &title, (stack.title_left, 0), rtl)?;
    blend(&mut bitmap, &body, (stack.body_left, stack.body_top), rtl)?;
    bitmap.apply_opacity(if self.high_contrast {
      OPACITY_HIGH_CONTRAST
    } else {
      OPACITY
    });
    Ok(bitmap)
  }
}

/// Draws a paragraph black on white, then blends it into `bitmap` with its
/// corner at `origin`. Rows share the right edge when `rtl` is set.
fn blend(bitmap: &mut Bitmap, paragraph: &Paragraph, origin: (i32, i32), rtl: bool) -> Result<()> {
  let block = &paragraph.block;
  let width = block.width();
  if width == 0 {
    return Ok(());
  }
  let columns = usize::try_from(width)?;
  let height = usize::try_from(block.height())?;
  let mut rgb = vec![u8::MAX; columns * height * RGB_BYTES_PER_PIXEL];
  let mut row_top = 0;
  for row in &block.rows {
    let glyphs = paragraph.text.glyphs(row.range.clone())?;
    let left = if rtl { width - row.width } else { 0 };
    paragraph
      .font
      .draw(&glyphs, &mut rgb, columns, left, row_top)?;
    row_top += block.row_height;
  }
  bitmap.blend_text(
    usize::try_from(origin.0)?,
    usize::try_from(origin.1)?,
    &rgb,
    columns,
  );
  Ok(())
}
