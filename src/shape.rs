//! Turns text into positioned glyphs: the order of mixed-direction text and
//! the joining and stacking of letters, with HarfRust.

use std::ops::Range;
use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use harfrust::{Buffer, Direction, Feature, Script, ShapeOptions, ShaperFont, Tag, unicode};
use unicode_bidi::{BidiInfo, Level};

/// Features that scripts drawn without OpenType layout must not get.
///
/// GDI lays out Latin, Cyrillic, Greek and the East Asian scripts glyph by
/// glyph from the character map. Kerning and ligatures are what a shaper would
/// add on top.
const PLAIN_FEATURES_OFF: [&[u8; 4]; 4] = [b"kern", b"liga", b"clig", b"calt"];

/// The advance of a shaped glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advance {
  /// The glyph's own advance, which the rasterizer hints.
  Own,
  /// An advance in font units that shaping set, as for a mark.
  Units(i32),
}

/// One glyph of shaped text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
  /// Index of the glyph in the font.
  pub id: u32,
  /// Byte offset in the text of the first `char` the glyph stands for.
  pub cluster: usize,
  pub advance: Advance,
  /// Shift of the glyph from the pen in font units, right and up.
  pub offset: (i32, i32),
}

/// A font as the shaper reads it.
pub struct Shaper {
  font: harfrust::Font,
}

impl Shaper {
  /// Reads font `index` from the bytes of a font file, where `index` is a
  /// FreeType face index that may select a named instance.
  ///
  /// # Errors
  ///
  /// Fails when the bytes hold no such font or the font no such instance.
  pub fn new(bytes: Arc<Vec<u8>>, index: isize) -> Result<Shaper> {
    let (face, instance) = split_index(index)?;
    let bytes: Arc<dyn AsRef<[u8]> + Send + Sync> = bytes;
    let font = harfrust::Font::new(bytes, face)
      .with_context(|| format!("file holds no font numbered {face}"))?;
    let Some(instance) = instance else {
      return Ok(Shaper { font });
    };
    // read-fonts falls back to the default instance for an index it lacks,
    // which would measure another instance than FreeType draws
    ensure!(
      instance < font.named_instances().len(),
      "font {face} has no named instance numbered {instance}"
    );
    Ok(Shaper {
      font: font.instance_builder().named_instance(instance).build(),
    })
  }

  /// Font units in one em.
  pub fn units_per_em(&self) -> i32 {
    i32::from(self.font.units_per_em())
  }

  /// Analyses the directions in `text`, whose paragraphs run right to left
  /// when `rtl` is set.
  pub fn text<'a>(&'a self, text: &'a str, rtl: bool) -> Text<'a> {
    let level = if rtl { Level::rtl() } else { Level::ltr() };
    Text {
      shaper: self,
      text,
      bidi: BidiInfo::new(text, Some(level)),
    }
  }
}

/// A text whose directions are known, ready to be shaped row by row.
pub struct Text<'a> {
  shaper: &'a Shaper,
  text: &'a str,
  bidi: BidiInfo<'a>,
}

impl Text<'_> {
  /// Returns the advance of each `char` of the text, given the advance of a
  /// glyph. The advance of several glyphs or chars that belong together goes
  /// to the first of the chars.
  ///
  /// # Errors
  ///
  /// Fails when the text cannot be shaped or `advance` fails.
  pub fn advances(&self, mut advance: impl FnMut(&Glyph) -> Result<i32>) -> Result<Vec<i32>> {
    let mut by_byte = vec![0; self.text.len()];
    for paragraph in &self.bidi.paragraphs {
      for glyph in self.glyphs(paragraph.range.clone())? {
        by_byte[glyph.cluster] += advance(&glyph)?;
      }
    }
    Ok(
      self
        .text
        .char_indices()
        .map(|(index, _)| by_byte[index])
        .collect(),
    )
  }

  /// Shapes the bytes `row` of the text, which lie in one paragraph, and
  /// returns the glyphs from left to right.
  ///
  /// # Errors
  ///
  /// Fails when the font cannot shape the text.
  pub fn glyphs(&self, row: Range<usize>) -> Result<Vec<Glyph>> {
    let mut glyphs = Vec::new();
    if row.is_empty() {
      return Ok(glyphs);
    }
    let paragraph = self
      .bidi
      .paragraphs
      .iter()
      .find(|paragraph| paragraph.range.contains(&row.start))
      .expect("a row lies in a paragraph of its text");
    let (levels, runs) = self.bidi.visual_runs(paragraph, row);
    let font = ShaperFont::new(&self.shaper.font);
    for run in runs {
      let rtl = levels[run.start].is_rtl();
      let mut scripts = script_runs(self.text, run);
      if rtl {
        // within a right-to-left run the last script comes first on the row
        scripts.reverse();
      }
      for (range, script) in scripts {
        self.shape(&font, range, script, rtl, &mut glyphs)?;
      }
    }
    Ok(glyphs)
  }

  fn shape(
    &self,
    font: &ShaperFont,
    range: Range<usize>,
    script: Script,
    rtl: bool,
    glyphs: &mut Vec<Glyph>,
  ) -> Result<()> {
    let mut buffer = Buffer::new();
    buffer.push_str(&self.text[range.clone()]);
    buffer.set_direction(if rtl {
      Direction::RightToLeft
    } else {
      Direction::LeftToRight
    });
    buffer.set_script(Some(script));
    let features: Vec<Feature> = if is_plain(script) {
      PLAIN_FEATURES_OFF
        .iter()
        .map(|tag| Feature::new(Tag::new(tag), 0, ..))
        .collect()
    } else {
      Vec::new()
    };
    harfrust::shape(font, &mut buffer, ShapeOptions::new().features(&features))
      .with_context(|| format!("cannot shape {:?}", &self.text[range.clone()]))?;

    let infos = buffer.glyph_infos();
    let positions = buffer.glyph_positions();
    for (info, position) in infos.iter().zip(positions) {
      let own = font.glyph_h_advance(harfrust::GlyphId::new(info.glyph_id));
      glyphs.push(Glyph {
        id: info.glyph_id,
        // clusters count from the start of what was pushed
        cluster: range.start + usize::try_from(info.cluster)?,
        advance: if position.x_advance == own {
          Advance::Own
        } else {
          Advance::Units(position.x_advance)
        },
        offset: (position.x_offset, position.y_offset),
      });
    }
    Ok(())
  }
}

/// Whether text that starts with `title`, or with `body` when the title has no
/// letters, runs right to left: the direction of its first letter that has one.
pub fn is_rtl(title: &str, body: &str) -> bool {
  [title, body]
    .into_iter()
    .map(unicode_bidi::get_base_direction_full)
    .find(|direction| *direction != unicode_bidi::Direction::Mixed)
    .is_some_and(|direction| direction == unicode_bidi::Direction::Rtl)
}

/// Splits a FreeType face index into the font's number in its file and the
/// named instance it selects, counted from 0 as in the `fvar` table.
///
/// FreeType and fontconfig keep the font in the low 16 bits and the instance
/// plus one above them, with 0 there for the default instance.
fn split_index(index: isize) -> Result<(u32, Option<u32>)> {
  let index =
    u32::try_from(index).with_context(|| format!("font index {index} is negative or too large"))?;
  Ok((index & 0xFFFF, (index >> 16).checked_sub(1)))
}

/// Whether GDI draws `script` without OpenType layout.
fn is_plain(script: Script) -> bool {
  [
    Script::LATIN,
    Script::CYRILLIC,
    Script::GREEK,
    Script::HAN,
    Script::HIRAGANA,
    Script::KATAKANA,
    Script::HANGUL,
    // text of spaces, digits and punctuation alone
    Script::COMMON,
  ]
  .contains(&script)
}

/// Splits the bytes `range` of `text` into runs of one script, in text order.
///
/// Spaces, digits, punctuation and combining marks have no script of their
/// own. They join the run before them, and the run after them at the start.
fn script_runs(text: &str, range: Range<usize>) -> Vec<(Range<usize>, Script)> {
  let mut runs: Vec<(Range<usize>, Script)> = Vec::new();
  for (index, char) in text[range.clone()].char_indices() {
    let at = range.start + index;
    let end = at + char.len_utf8();
    let script = unicode::script(u32::from(char));
    let neutral = script == Script::COMMON || script == Script::INHERITED;
    match runs.last_mut() {
      Some((last, of)) if neutral || *of == script => last.end = end,
      // a run of neutrals so far takes the script of its first letter
      Some((last, of)) if *of == Script::COMMON => {
        last.end = end;
        *of = script;
      }
      _ => runs.push((at..end, if neutral { Script::COMMON } else { script })),
    }
  }
  runs
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_first_letter_with_a_direction_decides() {
    assert!(!is_rtl("Activate Windows", ""));
    assert!(is_rtl("تنشيط Windows", "Go to Settings"));
    // digits and punctuation have no direction of their own
    assert!(is_rtl("123 ", "עבור אל"));
    // a first line without letters decides nothing either
    assert!(is_rtl("1\nעבור", "Go"));
    assert!(is_rtl("\nעבור", ""));
    assert!(!is_rtl("", ""));
  }

  #[test]
  fn an_index_holds_the_font_and_its_named_instance() {
    assert_eq!(split_index(1).ok(), Some((1, None)));
    // fontconfig's index of Noto Sans CJK JP Regular in NotoSansCJK-VF.otf.ttc
    assert_eq!(split_index(262_144).ok(), Some((0, Some(3))));
    assert_eq!(split_index(327_681).ok(), Some((1, Some(4))));
  }

  #[test]
  fn neutrals_join_the_script_around_them() {
    let text = "1. تنشيط Windows 11.";
    let runs = script_runs(text, 0..text.len());
    let parts: Vec<(&str, Script)> = runs
      .iter()
      .map(|(range, script)| (&text[range.clone()], *script))
      .collect();
    assert_eq!(
      parts,
      [
        ("1. تنشيط ", Script::ARABIC),
        ("Windows 11.", Script::LATIN)
      ]
    );
  }

  #[test]
  fn text_without_letters_is_one_neutral_run() {
    assert_eq!(script_runs("12 34", 0..5), [(0..5, Script::COMMON)]);
  }
}
