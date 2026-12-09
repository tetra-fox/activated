//! Renders the watermark bitmap the way Windows does, for any backend.

use std::path::PathBuf;

use anyhow::{Context, Result};
use freetype::Library;

use crate::text::Font;
use crate::watermark::blend::{Bitmap, RGB_BYTES_PER_PIXEL};
use crate::watermark::layout::{self, Block};
use crate::watermark::{
  BODY_POINTS, OPACITY, OPACITY_HIGH_CONTRAST, TITLE_POINTS, WRAP_DIVISOR, position, units,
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
  /// Index of the face in the font file.
  pub font_index: isize,
  /// Whether to draw fully opaque, as Windows does in high contrast mode.
  pub high_contrast: bool,
}

/// The screen a watermark is fitted to, in the terms Windows measures it in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
  /// Scale of the screen in 120ths: 120 is 100%, 180 is 150%.
  pub scale_120: u32,
  /// Width of the screen in physical pixels.
  pub width: i32,
  /// Right and bottom edge of the work area in physical pixels. Windows
  /// measures them from the screen's top-left corner.
  pub work: (i32, i32),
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
  text: &'a str,
  font: Font,
  block: Block,
}

/// A bitmap and the inputs it was rendered for.
struct Rendered {
  dpi: i32,
  screen_width: i32,
  bitmap: Bitmap,
}

/// Renders one spec, and again only when the screen it is for changes.
pub struct Cache {
  spec: Spec,
  rendered: Option<Rendered>,
}

impl Cache {
  pub fn new(spec: Spec) -> Cache {
    Cache {
      spec,
      rendered: None,
    }
  }

  /// Returns the watermark for `target` and its place there, as Windows
  /// sizes and places it.
  ///
  /// # Errors
  ///
  /// Fails when the font cannot be opened or a glyph cannot be drawn.
  pub fn frame(&mut self, target: &Target) -> Result<Frame<'_>> {
    let dpi = units::dpi(target.scale_120);
    let bitmap = self.bitmap(dpi, target.width)?;
    let size = (
      i32::try_from(bitmap.width())?,
      i32::try_from(bitmap.height())?,
    );
    Ok(Frame {
      bitmap,
      size,
      origin: position::origin(target.work, size),
    })
  }

  /// Returns the bitmap for a screen `screen_width` physical pixels wide at `dpi`.
  fn bitmap(&mut self, dpi: i32, screen_width: i32) -> Result<&Bitmap> {
    let rendered = match self.rendered.take() {
      Some(rendered) if rendered.dpi == dpi && rendered.screen_width == screen_width => rendered,
      _ => Rendered {
        dpi,
        screen_width,
        bitmap: render(&self.spec, dpi, screen_width)?,
      },
    };
    Ok(&self.rendered.insert(rendered).bitmap)
  }
}

/// Renders `spec` for a screen `screen_width` physical pixels wide at `dpi`.
fn render(spec: &Spec, dpi: i32, screen_width: i32) -> Result<Bitmap> {
  let library = Library::init().context("freetype failed to start")?;
  let max_width = screen_width / WRAP_DIVISOR;
  let measure = |text, points| -> Result<Paragraph> {
    let height = units::pixel_height(points, dpi);
    let font = Font::open(&library, &spec.font_path, spec.font_index, height)?;
    let block = layout::wrap(text, &font.advances(text)?, font.row_height(), max_width);
    Ok(Paragraph { text, font, block })
  };
  let title = measure(&spec.title, TITLE_POINTS)?;
  let body = measure(&spec.body, BODY_POINTS)?;

  let stack = layout::stack(&title.block, &body.block);
  let mut bitmap = Bitmap::new(
    usize::try_from(stack.width)?,
    usize::try_from(stack.height)?,
  );
  blend(&mut bitmap, &title, 0)?;
  blend(&mut bitmap, &body, usize::try_from(stack.body_top)?)?;
  bitmap.apply_opacity(if spec.high_contrast {
    OPACITY_HIGH_CONTRAST
  } else {
    OPACITY
  });
  Ok(bitmap)
}

/// Draws a paragraph black on white, then blends it into `bitmap` from row `top`.
fn blend(bitmap: &mut Bitmap, paragraph: &Paragraph, top: usize) -> Result<()> {
  let block = &paragraph.block;
  let width = usize::try_from(block.width())?;
  if width == 0 {
    return Ok(());
  }
  let height = usize::try_from(block.height())?;
  let mut rgb = vec![u8::MAX; width * height * RGB_BYTES_PER_PIXEL];
  let mut row_top = 0;
  for row in &block.rows {
    paragraph
      .font
      .draw(&paragraph.text[row.range.clone()], &mut rgb, width, row_top)?;
    row_top += block.row_height;
  }
  bitmap.blend_text(0, top, &rgb, width);
  Ok(())
}
