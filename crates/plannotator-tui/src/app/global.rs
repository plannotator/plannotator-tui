//! Comments on the whole document (`change-comment`): made in the comment box like any other,
//! on no text. The notes rail lists them first, under a heading of their own as the code
//! review's "Whole change", and keeps them there while the document scrolls; the feedback
//! lists them last.

use anyhow::Result;
use plannotator_tui_schema::{Annotation, Provenance};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::draw::accent;
use super::{App, Focus, Mode};
use crate::theme::palette;
use crate::ui::compose::Compose;
use crate::wrap::wrap_line;

/// Lines of a comment its bubble shows, as in the code review's rail: these bubbles do not
/// scroll away with the text.
const BODY_LINES: usize = 4;

impl App {
    /// What the comment is on, in the person's words.
    pub(super) fn subject(&self) -> &'static str {
        match &self.open.source.provenance {
            Provenance::AgentMessage { message_id: Some(_), .. } => "reply",
            _ => "document",
        }
    }

    pub(super) fn start_global_comment(&mut self) {
        self.compose = Compose::default();
        self.mode = Mode::ComposeGlobal;
    }

    /// Save what the comment box holds and select it in the rail. An empty comment saves
    /// nothing.
    pub(super) fn save_global_comment(&mut self, body: String) -> Result<()> {
        if !body.is_empty() {
            self.open.store.add_global(body)?;
            self.rail_cursor = self.open.store.globals().len() - 1;
            self.mark_unsent();
            self.sync_tree_counts();
            self.status = Some("comment saved".into());
        }
        self.clear_selection();
        Ok(())
    }

    /// Draw the comments on the whole document at the top of the rail. Returns the first row
    /// left for the notes on its text, and the bubbles drawn.
    pub(super) fn draw_global_notes(&self, frame: &mut Frame, rail: Rect) -> (u16, Vec<(Rect, String)>) {
        let notes = self.open.store.globals();
        if notes.is_empty() || rail.height == 0 {
            return (rail.y, Vec::new());
        }
        let width = usize::from(rail.width.saturating_sub(4)).max(1);
        let bodies: Vec<Vec<Line<'static>>> = notes.iter().map(|note| body_lines(note, width)).collect();
        let height = |index: usize| bodies.get(index).map_or(0, |lines| lines.len() + 2);
        // Notes on the text keep at least half the rail.
        let on_text = !self.open.store.placed().is_empty();
        let room = usize::from(if on_text { rail.height / 2 } else { rail.height }).saturating_sub(1);
        // The selected one is always among those shown.
        let selected = Some(self.rail_cursor).filter(|&index| index < notes.len());
        let last = selected.unwrap_or(0);
        let first =
            (0..last).find(|&first| (first..=last).map(height).sum::<usize>() <= room).unwrap_or(last);

        let mut bubbles = Vec::new();
        let mut y = rail.y + 1;
        for (index, (note, lines)) in notes.iter().zip(&bodies).enumerate().skip(first) {
            let used = usize::from(y - rail.y - 1);
            if index > first && used + height(index) > room {
                break;
            }
            let rect = Rect { y, height: (height(index) as u16).min(rail.bottom() - y), ..rail };
            if rect.height < 3 {
                break;
            }
            let border = if self.focus == Focus::Rail && selected == Some(index) {
                Style::new().fg(accent(note.anchor.kind())).bold()
            } else {
                Style::new().fg(Color::DarkGray)
            };
            self.draw_bubble(frame, rect, note, lines.clone(), border);
            bubbles.push((rect, note.id.clone()));
            y = rect.bottom();
        }
        let shown = if bubbles.len() < notes.len() {
            format!(" \u{b7} {} of {}", bubbles.len(), notes.len())
        } else {
            String::new()
        };
        let heading = Span::styled(
            format!(" Whole {}{shown}", self.subject()),
            Style::new().fg(palette().accent).bold(),
        );
        frame.render_widget(Paragraph::new(Line::from(heading)), Rect { height: 1, ..rail });
        // A free row keeps the notes on the text out from under the heading.
        (y + 1, bubbles)
    }
}

/// The comment wrapped to `width`, cut to [`BODY_LINES`].
fn body_lines(note: &Annotation, width: usize) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = note
        .body
        .split('\n')
        .flat_map(|line| wrap_line(&Line::from(line.to_owned()), &[], width).into_iter().map(|row| row.line))
        .collect();
    if lines.len() > BODY_LINES {
        lines.truncate(BODY_LINES);
        if let Some(last) = lines.last_mut() {
            last.spans.push(Span::raw(" \u{2026}"));
        }
    }
    lines
}
