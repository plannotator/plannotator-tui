//! Mermaid blocks in the open document: `toggle-diagram`, notes on a drawing, and drawings
//! that arrive after the first frame.
//!
//! A drawing has no source under its cells, so what a key or the mouse does to it, it does
//! to the whole block. One line of the source is noted with the source showing.

use plannotator_tui_schema::Kind;

use super::selection::Selection;
use super::{App, Mode};
use crate::keys::Action;
use crate::layout::{DIAGRAM_WAIT, DocLayout, Toggled};
use crate::store::Placed;

impl App {
    /// `toggle-diagram`: the selected block as a diagram, or as its source again.
    pub(super) fn toggle_diagram(&mut self) {
        let Some(toggled) = self.open.layout.toggle_diagram(self.selected) else {
            self.status = Some("not a Mermaid diagram".to_owned());
            return;
        };
        self.select_block(self.selected);
        self.status = Some(match toggled {
            Toggled::Diagram => "diagram shown".to_owned(),
            Toggled::Source => "source shown".to_owned(),
            Toggled::Undrawn(reason) => reason,
        });
    }

    /// The footer's hint on a diagram: the key and what it would show.
    pub(super) fn diagram_hint(&self) -> Option<String> {
        if !self.open.layout.is_diagram(self.selected) {
            return None;
        }
        let shows = if self.open.layout.shows_diagram(self.selected) { "source" } else { "diagram" };
        self.keys.labelled(Action::ToggleDiagram, shows)
    }

    /// The first and last source byte of the block drawn as a diagram at document row `row`.
    pub(super) fn diagram_bounds_at(&self, row: usize) -> Option<(usize, usize)> {
        let block = self.open.layout.block_at_row(row)?;
        if !self.open.layout.shows_diagram(block) {
            return None;
        }
        self.open.layout.text_bounds(block)
    }

    /// Grow the finished selection from `start` to `end` over the whole of a drawing it
    /// starts or ends in, as it means the whole block. Where it starts now.
    pub(super) fn cover_diagrams(&mut self, start: (usize, usize), end: (usize, usize)) -> (usize, usize) {
        let layout = &self.open.layout;
        let rows_of = |row: usize| {
            let block = layout.block_at_row(row).filter(|&block| layout.shows_diagram(block))?;
            let block = layout.blocks.get(block)?;
            let last = block.rows.last()?;
            Some((
                block.first_row,
                (block.first_row + block.rows.len() - 1, last.cells.len().saturating_sub(1)),
            ))
        };
        let (first, last) = (rows_of(start.0), rows_of(end.0));
        if first.is_none() && last.is_none() {
            return start;
        }
        let start = first.map_or(start, |(top, _)| (top, 0));
        let end = last.map_or(end, |(_, bottom)| bottom);
        self.selection = Some(Selection::finished(start, end));
        start
    }

    /// The note a drawing shows, and whether it is on the whole diagram. A note on part of
    /// the source marks the gutter alone: nothing says which part of the drawing it means.
    pub(super) fn diagram_note(&self, block: usize, placed: &[Placed<'_>]) -> Option<(Kind, bool)> {
        if !self.open.layout.shows_diagram(block) {
            return None;
        }
        let (first, last) = self.open.layout.text_bounds(block)?;
        placed
            .iter()
            .filter(|note| self.open.doc.overlaps(block, note.range))
            .map(|note| (note.kind(), note.range.start <= first && note.range.end > last))
            .max_by_key(|&(kind, whole)| (whole, super::draw::priority(kind)))
    }

    /// Wait briefly, once, for the diagrams a new layout asked for.
    pub(super) fn wait_for_new_diagrams(&mut self) {
        if self.open.layout.has_new_diagrams() {
            self.keep_view(|layout| layout.settle_diagrams(DIAGRAM_WAIT));
        }
    }

    /// Lay the document out `width` columns wide. With diagrams in it, the block at the top
    /// of the view stays there: their rows come and go as they are drawn again.
    pub(super) fn reflow(&mut self, width: usize) {
        if self.open.layout.has_diagrams() {
            self.keep_view(|layout| {
                layout.reflow(width);
                layout.settle_diagrams(DIAGRAM_WAIT);
                true
            });
        } else {
            self.open.layout.reflow(width);
        }
    }

    /// Whether a drawing may take its place now. Not while rows are being pointed at: a
    /// selection, a comment box and the cursor hold on to the rows they are on.
    pub(super) fn may_place_diagrams(&self) -> bool {
        self.pending.is_none() && self.selection.is_none() && !self.roam && self.mode == Mode::Browse
    }

    /// Put diagrams drawn since the last look in place, out of the reader's sight: what is
    /// on screen does not move.
    pub(super) fn poll_diagrams(&mut self) -> bool {
        if !self.may_place_diagrams() || !self.open.layout.has_diagrams() {
            return false;
        }
        let view = self.scroll..self.scroll + usize::from(self.geometry.doc.height);
        self.keep_view(|layout| layout.poll_diagrams(&view))
    }

    /// Show the source of `block` while a search match in it is the current one.
    pub(super) fn reveal_source(&mut self, block: Option<usize>) {
        self.keep_view(|layout| layout.reveal_source(block));
    }

    /// Make a change to the layout that may give blocks more or fewer rows, and keep the
    /// block at the top of the view, and the cursor's, where they are on screen. Returns
    /// what `change` does: whether any row changed.
    fn keep_view(&mut self, change: impl FnOnce(&mut DocLayout) -> bool) -> bool {
        let layout = &self.open.layout;
        let place = |row: usize| {
            let block = layout.blocks.partition_point(|b| b.first_row <= row).saturating_sub(1);
            (block, row - layout.blocks.get(block).map_or(row, |b| b.first_row))
        };
        let (top, cursor) = (place(self.scroll), place(self.cursor.0));
        if !change(&mut self.open.layout) {
            return false;
        }
        // The view may start at the gap row under a block; the cursor is always on text.
        let row = |(block, below): (usize, usize), rows_below: usize| {
            let block = self.open.layout.blocks.get(block);
            block.map_or(0, |b| b.first_row + below.min((b.rows.len() + rows_below).saturating_sub(1)))
        };
        (self.scroll, self.cursor.0) = (row(top, 1), row(cursor, 0));
        let columns = self.open.layout.row(self.cursor.0).map_or(0, |row| row.cells.len());
        self.cursor.1 = self.cursor.1.min(columns.saturating_sub(1));
        self.scroll_by(0);
        true
    }
}
