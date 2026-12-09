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
/// breaks at a space once the next word passes `max_width`, and once at every
/// CR LF pair, lone CR and lone LF. The spaces at a break belong to neither
/// row. A single word wider than `max_width` stays whole. An empty line is a
/// row without width, and an empty text has no rows.
///
/// # Panics
///
/// Panics if `advances` is shorter than the number of chars in `text`.
pub fn wrap(text: &str, advances: &[i32], row_height: i32, max_width: i32) -> Block {
  let mut rows = Vec::new();
  if text.is_empty() {
    return Block { rows, row_height };
  }
  let mut rest = text;
  let mut advances = advances;
  loop {
    let offset = text.len() - rest.len();
    let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
    let (paragraph, tail) = rest.split_at(end);
    let (widths, after) = advances.split_at(paragraph.chars().count());
    if paragraph.is_empty() {
      rows.push(Row {
        range: offset..offset,
        width: 0,
      });
    } else {
      wrap_paragraph(paragraph, widths, max_width, offset, &mut rows);
    }
    let line_break = if tail.starts_with("\r\n") {
      2
    } else {
      tail.len().min(1)
    };
    if line_break == 0 {
      break;
    }
    // the chars of a line break have advances that no row uses
    advances = &after[line_break..];
    rest = &tail[line_break..];
  }
  Block { rows, row_height }
}

fn wrap_paragraph(text: &str, widths: &[i32], max_width: i32, offset: usize, rows: &mut Vec<Row>) {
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
  /// Left edge of the first block in pixels.
  pub title_left: i32,
  /// Left edge of the second block in pixels.
  pub body_left: i32,
}

/// Stacks the body directly under the title. The two share their left edge,
/// or their right edge when the text runs right to left (`rtl`). The spare
/// columns stay on the right either way.
pub fn stack(title: &Block, body: &Block, rtl: bool) -> Stack {
  let width = title.width().max(body.width());
  let left = |block: &Block| if rtl { width - block.width() } else { 0 };
  Stack {
    width: width + PAD_RIGHT,
    height: title.height() + body.height(),
    body_top: title.height(),
    title_left: left(title),
    body_left: left(body),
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
  fn an_empty_line_is_a_row() {
    assert_eq!(rows("a\n\nb", 1000), [("a", 10), ("", 0), ("b", 10)]);
    assert_eq!(rows("\nb", 1000), [("", 0), ("b", 10)]);
  }

  #[test]
  fn every_kind_of_line_break_breaks_once() {
    assert_eq!(
      rows("a\r\nb\rc\nd", 1000),
      [("a", 10), ("b", 10), ("c", 10), ("d", 10)]
    );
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
      stack(&title, &body, false),
      Stack {
        width: 66,
        height: 67,
        body_top: 27,
        title_left: 0,
        body_left: 0,
      }
    );
  }

  #[test]
  fn right_to_left_blocks_share_their_right_edge() {
    let title = wrap("abcd", &[10; 4], 27, 1000);
    let body = wrap("abcdef gh", &[10; 9], 20, 60);
    let stack = stack(&title, &body, true);
    // the body is 60 wide and the title 40. the padding stays on the right
    assert_eq!(
      (stack.width, stack.title_left, stack.body_left),
      (66, 20, 0)
    );
  }

  #[test]
  fn empty_text_has_no_rows() {
    assert_eq!(wrap("", &[], 20, 100).height(), 0);
  }
}
