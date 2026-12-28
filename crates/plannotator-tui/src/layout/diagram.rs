//! A top-level `mermaid` block drawn as a diagram in place of its source.
//!
//! The drawing is made on another thread (`drawer`) and only ever replaces rows: the
//! block's rendered text and its source map stay the code's, so notes, search and the
//! feedback read the same text whichever is shown. Until a drawing is there, and whenever
//! there is none, the block draws as the code block it is.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Instant;

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr as _;

use super::code::{BAR_PREFIX, BAR_WIDTH};
use super::drawer::{self, Drawing};
use crate::mermaid::{Stop, Undrawn};
use crate::theme::palette;
use crate::wrap::Row;

/// Marks a drawing's words, whatever the colours are; its lines never have it.
pub(crate) const WORD: Modifier = Modifier::BOLD;

#[derive(Debug)]
pub(crate) struct Diagram {
    source: String,
    /// The reader asked for the source.
    source_picked: bool,
    /// A search match inside the source is being shown.
    source_revealed: bool,
    /// The drawing came while the source was on screen: it waits until the block is not, or
    /// the reader asks for it.
    held: bool,
    /// Columns a drawing may take.
    room: usize,
    state: State,
}

#[derive(Debug)]
enum State {
    /// To be drawn, at `room`.
    New,
    Drawing {
        answer: Receiver<Drawing>,
        stop: Stop,
    },
    Drawn(Vec<String>),
    Undrawn(Undrawn),
}

/// What `toggle-diagram` did to a block.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Toggled {
    Diagram,
    Source,
    /// Nothing: there is no drawing to show, and why.
    Undrawn(String),
}

/// A drawing nobody will see is not finished.
impl Drop for Diagram {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Diagram {
    /// The diagram of a code block whose fence says `lang`; `None` for any other language.
    pub(super) fn of(lang: &str, lines: &[Line<'_>]) -> Option<Self> {
        if !lang.eq_ignore_ascii_case("mermaid") {
            return None;
        }
        let source = lines.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
        let (source_picked, source_revealed, held) = (false, false, false);
        Some(Self { source, source_picked, source_revealed, held, room: 0, state: State::New })
    }

    pub(super) fn source(&self) -> &str {
        &self.source
    }

    fn stop(&self) {
        if let State::Drawing { stop, .. } = &self.state {
            stop.stop();
        }
    }

    /// Fit the diagram to a column `width` wide. A drawing that still fits stays; otherwise
    /// the block is to be drawn again, if that may help.
    pub(super) fn fit(&mut self, width: usize) {
        let room = width.saturating_sub(BAR_WIDTH);
        let stays = match &self.state {
            State::New => true,
            State::Drawing { .. } => room == self.room,
            State::Drawn(rows) => rows.iter().all(|row| row.width() <= room),
            State::Undrawn(reason) => !reason.may_fit(room),
        };
        if !stays {
            self.stop();
            self.state = State::New;
            self.held = false;
        }
        self.room = room;
    }

    /// Have the diagram drawn, unless that is done or under way.
    pub(super) fn begin(&mut self) {
        if matches!(self.state, State::New) {
            let stop = Stop::new();
            let answer = drawer::draw(self.source.clone(), self.room, stop.clone());
            self.state = State::Drawing { answer, stop };
        }
    }

    /// Take the drawing if it is ready by `deadline`. True when there is news.
    pub(super) fn settle(&mut self, deadline: Instant) -> bool {
        let State::Drawing { answer, .. } = &self.state else { return false };
        self.state = match answer.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Ok(rows)) => State::Drawn(rows),
            Ok(Err(reason)) => State::Undrawn(reason),
            Err(RecvTimeoutError::Disconnected) => State::Undrawn(Undrawn::Failed),
            Err(RecvTimeoutError::Timeout) => return false,
        };
        true
    }

    /// Keep the source showing, or let the drawing take its place.
    pub(super) fn hold(&mut self, held: bool) {
        self.held = held;
    }

    pub(super) fn is_drawing(&self) -> bool {
        matches!(self.state, State::Drawing { .. })
    }

    /// Whether the drawing is what the block shows.
    pub(super) fn is_shown(&self) -> bool {
        let source = self.source_picked || self.source_revealed || self.held;
        matches!(self.state, State::Drawn(_)) && !source
    }

    pub(super) fn toggle(&mut self) -> Toggled {
        match &self.state {
            State::New | State::Drawing { .. } => Toggled::Undrawn("still drawing this diagram".to_owned()),
            State::Undrawn(reason) => Toggled::Undrawn(reason.to_string()),
            State::Drawn(_) if self.is_shown() => {
                self.source_picked = true;
                Toggled::Source
            }
            State::Drawn(_) => {
                (self.source_picked, self.source_revealed, self.held) = (false, false, false);
                Toggled::Diagram
            }
        }
    }

    /// Show the source while a search match in it is the current one. True when that changes
    /// what is shown.
    pub(super) fn reveal(&mut self, reveal: bool) -> bool {
        let before = self.is_shown();
        self.source_revealed = reveal;
        before != self.is_shown()
    }

    /// The drawing beside the code bar, every row as wide as the widest and with no source
    /// byte in any cell. `None` when the source is what the block shows.
    pub(super) fn rows(&self) -> Option<Vec<Row>> {
        let State::Drawn(drawing) = &self.state else { return None };
        if !self.is_shown() {
            return None;
        }
        let widest = drawing.iter().map(|row| row.width()).max().unwrap_or(0);
        let bar = Style::new().fg(palette().code_comment);
        let line = Style::new().fg(palette().idle_fg);
        let word = Style::new().add_modifier(WORD);
        let rows = drawing.iter().map(|text| {
            let mut spans = vec![Span::styled(BAR_PREFIX, bar)];
            let chars: Vec<char> = text.chars().collect();
            for (index, &ch) in chars.iter().enumerate() {
                let beside =
                    |at: Option<usize>| at.and_then(|at| chars.get(at)).is_none_or(|c| !c.is_alphanumeric());
                // The points of a decision's diamond are drawn with these two.
                let point =
                    matches!(ch, '<' | '>') && beside(index.checked_sub(1)) && beside(Some(index + 1));
                let style = if is_line(ch) || point { line } else { word };
                match spans.last_mut() {
                    Some(last) if last.style == style => last.content.to_mut().push(ch),
                    _ => spans.push(Span::styled(ch.to_string(), style)),
                }
            }
            spans.push(Span::raw(" ".repeat(widest - text.width())));
            Row { line: Line::from(spans), cells: vec![None; BAR_WIDTH + widest] }
        });
        Some(rows.collect())
    }
}

/// Arrows, box drawing and geometric shapes: the diagram's lines, not its words.
fn is_line(ch: char) -> bool {
    matches!(ch, '\u{2190}'..='\u{21ff}' | '\u{2500}'..='\u{25ff}')
}

#[cfg(test)]
impl Diagram {
    /// A drawing under way that the test answers.
    pub(super) fn answer_by_hand(&mut self) -> std::sync::mpsc::Sender<Drawing> {
        let (sender, answer) = std::sync::mpsc::channel();
        self.state = State::Drawing { answer, stop: Stop::new() };
        sender
    }
}
