//! Reading on while a text box is open: the wheel, `PageUp` and `PageDown` scroll the
//! document under the box, which stays where it is. What is being written, and the text it
//! is on, do not change.

use ratatui::crossterm::event::{KeyCode, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use super::{App, Mode};

/// What the open box was placed by before the document scrolled under it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Held {
    pub(super) scroll: usize,
    /// The bubble of the note being edited, when the rail showed it.
    pub(super) bubble: Option<Rect>,
}

impl App {
    /// Whether a text box is open over the document.
    pub(super) fn writing(&self) -> bool {
        matches!(self.mode, Mode::Compose | Mode::ComposeGlobal | Mode::Edit(_) | Mode::AttachImage(_))
    }

    /// The wheel while writing; every other mouse event is ignored.
    pub(super) fn writing_mouse(&mut self, mouse: MouseEvent) {
        let rows = match mouse.kind {
            MouseEventKind::ScrollDown => 3,
            MouseEventKind::ScrollUp => -3,
            _ => return,
        };
        if self.in_tree(mouse.column, mouse.row) {
            self.tree_scroll_by(rows);
        } else {
            self.scroll_under_box(rows);
        }
    }

    /// `PageUp` and `PageDown` while writing, by half a page as in the document. False for
    /// any other key.
    pub(super) fn writing_page(&mut self, code: KeyCode) -> bool {
        let half = i64::from(self.geometry.doc.height.max(1)) / 2;
        match code {
            KeyCode::PageDown => self.scroll_under_box(half),
            KeyCode::PageUp => self.scroll_under_box(-half),
            _ => return false,
        }
        true
    }

    fn scroll_under_box(&mut self, rows: i64) {
        if self.held.is_none() {
            self.held = Some(Held { scroll: self.scroll, bubble: self.edited_bubble() });
        }
        self.scroll_by(rows);
    }

    /// Where the bubble of the note being edited was drawn last.
    fn edited_bubble(&self) -> Option<Rect> {
        let (Mode::Edit(id) | Mode::AttachImage(id)) = &self.mode else { return None };
        self.geometry.bubbles.iter().find(|(_, bubble)| bubble == id).map(|(rect, _)| *rect)
    }

    /// The bubble the box opens over: where it is, or was before the document scrolled.
    pub(super) fn box_bubble(&self) -> Option<Rect> {
        self.held.map_or_else(|| self.edited_bubble(), |held| held.bubble)
    }

    /// The scroll position floating widgets are placed by.
    pub(super) fn float_scroll(&self) -> usize {
        self.held.filter(|_| self.writing()).map_or(self.scroll, |held| held.scroll)
    }
}
