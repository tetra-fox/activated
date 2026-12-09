//! Word wrap and line stacking, as `DrawTextExW` with `DT_WORDBREAK` does them.

use std::ops::Range;

use super::PAD_RIGHT;

/// One row of text after wrapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
  /// Byte range of the row in the text it was wrapped from.
  pub range: Range<usize>,
  /// Width of the row in pixels.
  pub width: i32,
}

/// A text wrapped into rows of one font.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
  /// The rows, top to bottom.
  pub rows: Vec<Row>,
  /// Height of one row in pixels.
  pub row_height: i32,
}

impl Block {
  /// Width of the widest row in pixels.
  pub fn width(&self) -> i32 {
    self.rows.iter().map(|row| row.width).max().unwrap_or(0)
  }

  /// Height of all rows in pixels.
  pub fn height(&self) -> i32 {
    let rows = i32::try_from(self.rows.len()).expect("row count fits in i32");
    rows * self.row_height
  }
}

/// Wraps `text` into rows at most `max_width` pixels wide.
///
/// `advances` holds the advance of each `char` of `text` in pixels. A row
/// breaks at a space once the next word passes `max_width`, and at every line
/// feed. The spaces at a break belong to neither row. A single word wider than
/// `max_width` stays whole.
///
/// # Panics
///
/// Panics if `advances` is shorter than the number of chars in `text`.
pub fn wrap(text: &str, advances: &[i32], row_height: i32, max_width: i32) -> Block {
  let mut rows = Vec::new();
  let mut advances = advances.iter().copied();
  let mut offset = 0;
  for paragraph in text.split('\n') {
    let chars = paragraph.chars().count();
    let widths: Vec<i32> = advances.by_ref().take(chars).collect();
    assert_eq!(widths.len(), chars, "one advance per char");
    wrap_paragraph(paragraph, &widths, max_width, offset, &mut rows);
    // the line feed has an advance of its own that no row uses
    advances.next();
    offset += paragraph.len() + 1;
  }
  Block { rows, row_height }
}

fn wrap_paragraph(text: &str, widths: &[i32], max_width: i32, offset: usize, rows: &mut Vec<Row>) {
  if text.is_empty() {
    return;
  }
  let mut row = Row {
    range: offset..offset,
    width: 0,
  };
  // width of the spaces seen since the last word, not yet part of the row
  let mut gap = 0;
  let mut word: Option<Row> = None;
  let mut flush = |row: &mut Row, gap: &mut i32, word: Row| {
    let fits = row.width + *gap + word.width <= max_width;
    if row.range.is_empty() || fits {
      row.width += *gap + word.width;
      row.range.end = word.range.end;
    } else {
      rows.push(std::mem::replace(row, word));
    }
    *gap = 0;
  };
  for ((index, char), &width) in text.char_indices().zip(widths) {
    let at = offset + index;
    if char == ' ' {
      if let Some(word) = word.take() {
        flush(&mut row, &mut gap, word);
      }
      // leading spaces are drawn, so they count as part of the first row
      if row.range.is_empty() {
        row.width += width;
        row.range.end = at + 1;
      } else {
        gap += width;
      }
    } else {
      let word = word.get_or_insert(Row {
        range: at..at,
        width: 0,
      });
      word.width += width;
      word.range.end = at + char.len_utf8();
    }
  }
  if let Some(word) = word {
    flush(&mut row, &mut gap, word);
  }
  rows.push(row);
}

/// Where the two blocks sit in the bitmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stack {
  /// Width of the bitmap in pixels.
  pub width: i32,
  /// Height of the bitmap in pixels.
  pub height: i32,
  /// Top of the second block in pixels.
  pub body_top: i32,
}

/// Stacks the body directly under the title, both from the left edge.
pub fn stack(title: &Block, body: &Block) -> Stack {
  Stack {
    width: title.width().max(body.width()) + PAD_RIGHT,
    height: title.height() + body.height(),
    body_top: title.height(),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Wraps with every char 10 px wide and returns each row's text and width.
  fn rows(text: &str, max_width: i32) -> Vec<(&str, i32)> {
    let advances = vec![10; text.chars().count()];
    let block = wrap(text, &advances, 20, max_width);
    block
      .rows
      .iter()
      .map(|row| (&text[row.range.clone()], row.width))
      .collect()
  }

  #[test]
  fn keeps_a_fitting_text_on_one_row() {
    assert_eq!(rows("go to it", 80), [("go to it", 80)]);
  }

  #[test]
  fn breaks_before_the_word_that_passes_the_width() {
    assert_eq!(rows("go to it", 79), [("go to", 50), ("it", 20)]);
  }

  #[test]
  fn leaves_a_long_word_whole() {
    assert_eq!(
      rows("a settings b", 40),
      [("a", 10), ("settings", 80), ("b", 10)]
    );
  }

  #[test]
  fn breaks_at_line_feeds() {
    assert_eq!(rows("ab\ncd e", 1000), [("ab", 20), ("cd e", 40)]);
  }

  #[test]
  fn measures_non_ascii_by_char() {
    assert_eq!(
      rows("\u{e9}t\u{e9} ici", 30),
      [("\u{e9}t\u{e9}", 30), ("ici", 30)]
    );
  }

  #[test]
  fn stacks_body_under_title_with_right_padding() {
    let title = wrap("abcd", &[10; 4], 27, 1000);
    let body = wrap("abcdef gh", &[10; 9], 20, 60);
    assert_eq!(
      stack(&title, &body),
      Stack {
        width: 66,
        height: 67,
        body_top: 27
      }
    );
  }

  #[test]
  fn empty_text_has_no_rows() {
    assert_eq!(wrap("", &[], 20, 100).height(), 0);
  }
}
