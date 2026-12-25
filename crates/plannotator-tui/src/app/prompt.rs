//! The prompt a reply answers, quoted above the reply. It is drawn in rows of its own above
//! the document, never in it: no note can be anchored to it, it is not sent, and the
//! document's rows, selection and line numbers are the reply's alone.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr as _;

use super::App;
use crate::keys::Action;
use crate::wrap::wrap_line;

/// The most rows the prompt takes until `full-prompt` asks for all of it. A longer prompt
/// shows one row fewer and a row that says how much was cut.
pub(super) const PROMPT_ROWS: usize = 4;
/// The document keeps at least this many rows; a shorter pane drops the prompt.
const MIN_DOC_ROWS: u16 = 6;

impl App {
    /// The prompt the open reply answers, when this is a reply review that knows it.
    fn open_prompt(&self) -> Option<&str> {
        self.candidates.get(self.pick_open)?.prompt.as_deref().filter(|prompt| !prompt.trim().is_empty())
    }

    /// Whether the open reply has a prompt to quote, so `full-prompt` has something to do.
    pub(super) fn has_open_prompt(&self) -> bool {
        self.open_prompt().is_some()
    }

    /// The prompt's rows for text `width` columns wide in a body `height` rows tall. Empty
    /// when there is no prompt or no room for one.
    pub(super) fn prompt_rows(&self, width: u16, height: u16) -> Vec<Line<'static>> {
        let Some(prompt) = self.open_prompt() else { return Vec::new() };
        // One row is the gap between the prompt and the reply.
        let mut room = usize::from(height.saturating_sub(MIN_DOC_ROWS + 1));
        // The key that shows the rest, named on the row that says how much was cut.
        let mut more = String::new();
        if !self.prompt_whole {
            room = room.min(PROMPT_ROWS);
            more = self.keys.hint(Action::FullPrompt);
        }
        if room == 0 {
            return Vec::new();
        }
        quoted(prompt, usize::from(width).max(1), room, &more)
    }
}

/// Draw `rows` from `App::prompt_rows` at the top of the body: the quote bar in the gutter
/// column, the text in the document's columns.
pub(super) fn draw_prompt(frame: &mut Frame, rows: &[Line<'static>], gutter: Rect, doc: Rect) {
    let buf = frame.buffer_mut();
    let bar = Span::styled("\u{2502}", Style::new().dim());
    for (y, line) in (gutter.y..).zip(rows) {
        buf.set_span(gutter.x, y, &bar, 1);
        buf.set_line(doc.x, y, line, doc.width);
    }
}

/// `prompt` wrapped to `width`, dimmed, in at most `limit` rows. Blank lines are left out so
/// the rows hold text. When it does not fit, the last row says how many rows were cut and,
/// when `more` names a key, that the key shows them.
fn quoted(prompt: &str, width: usize, limit: usize, more: &str) -> Vec<Line<'static>> {
    let mut rows: Vec<String> = Vec::new();
    for line in prompt.lines().map(str::trim_end).filter(|line| !line.trim().is_empty()) {
        let offsets = vec![None; line.chars().count()];
        rows.extend(wrap_line(&Line::raw(line), &offsets, width).into_iter().map(|row| row.line.to_string()));
    }
    if rows.len() > limit && limit == 1 {
        // No room for the count: the first row says it goes on.
        rows.truncate(1);
        if let Some(first) = rows.first_mut() {
            while first.width() + 1 > width && first.pop().is_some() {}
            first.truncate(first.trim_end().len());
            first.push('\u{2026}');
        }
    } else if rows.len() > limit {
        let cut = rows.len() - (limit - 1);
        rows.truncate(limit - 1);
        let noun = if cut == 1 { "row" } else { "rows" };
        rows.push(if more.is_empty() {
            format!("\u{2026} {cut} more {noun} of the prompt")
        } else {
            format!("\u{2026} {cut} more {noun} of the prompt, {more} shows them")
        });
    }
    rows.into_iter().map(|row| Line::from(Span::styled(row, Style::new().dim()))).collect()
}

#[cfg(test)]
mod tests {
    use super::quoted;

    fn texts(prompt: &str, width: usize, limit: usize) -> Vec<String> {
        quoted(prompt, width, limit, "").iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_short_prompt_is_quoted_whole_without_its_blank_lines() {
        assert_eq!(texts("Fix the tests.\n\nKeep them fast.", 40, 4), ["Fix the tests.", "Keep them fast."]);
    }

    #[test]
    fn a_long_prompt_keeps_its_start_and_says_how_much_was_cut() {
        let prompt = (1..=9).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
        assert_eq!(
            texts(&prompt, 40, 4),
            ["line 1", "line 2", "line 3", "\u{2026} 6 more rows of the prompt"]
        );
    }

    #[test]
    fn wrapped_rows_count_against_the_limit() {
        let prompt = "one two three four five six seven eight nine ten";
        let rows = texts(prompt, 10, 3);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.first().map(String::as_str), Some("one two"));
        assert!(rows.last().is_some_and(|row| row.ends_with("more rows of the prompt")), "{rows:?}");
    }

    #[test]
    fn one_row_of_room_shows_the_start_of_the_prompt_not_just_the_count() {
        assert_eq!(texts("first line\nsecond line", 40, 1), ["first line\u{2026}"]);
        assert_eq!(texts("one two three four", 9, 1), ["one two\u{2026}"]);
        assert_eq!(texts("only line", 40, 1), ["only line"]);
    }
}
