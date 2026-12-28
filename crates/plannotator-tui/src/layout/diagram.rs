//! A top-level `mermaid` block drawn as a diagram in place of its source.
//!
//! The drawing is made on a thread of its own, one per block and width, and only ever
//! replaces rows: the block's rendered text and its source map stay the code's, so notes,
//! search and the feedback read the same text whichever is shown. Until a drawing is there,
//! and whenever there is none, the block draws as the code block it is.

use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr as _;

use super::code::{BAR_PREFIX, BAR_WIDTH};
use super::worker_panic::quietly;
use crate::mermaid::{self, Stop, Undrawn};
use crate::theme::palette;
use crate::wrap::Row;

/// A drawing not done by now is given up, and not tried again at another width.
const GIVE_UP: Duration = Duration::from_secs(2);
/// Room for a renderer that recurses over a deeply nested diagram: running out of stack
/// ends the process, which no `catch_unwind` stops. Only touched pages cost memory.
const STACK: usize = 64 << 20;

#[derive(Debug)]
pub(crate) struct Diagram {
    source: String,
    /// The reader asked for the source.
    source_picked: bool,
    /// A search match inside the source is being shown.
    source_revealed: bool,
    /// The width `state` is for.
    width: usize,
    state: State,
}

#[derive(Debug)]
enum State {
    New,
    Drawing { answer: Receiver<Result<Vec<String>, Undrawn>>, since: Instant, stop: Stop },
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

impl Diagram {
    /// The diagram of a code block whose fence says `lang`; `None` for any other language.
    pub(super) fn of(lang: &str, lines: &[Line<'_>]) -> Option<Self> {
        if !lang.eq_ignore_ascii_case("mermaid") {
            return None;
        }
        let source = lines.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
        Some(Self { source, source_picked: false, source_revealed: false, width: 0, state: State::New })
    }

    /// Start drawing for a column `width` wide, unless that is done, under way or hopeless.
    pub(super) fn ask(&mut self, width: usize) {
        let retry = match &self.state {
            State::New => true,
            State::Undrawn(reason) => reason.depends_on_width() && self.width != width,
            State::Drawing { .. } | State::Drawn(_) => self.width != width,
        };
        if !retry {
            return;
        }
        if let State::Drawing { stop, .. } = &self.state {
            stop.stop();
        }
        self.width = width;
        let (sender, answer) = channel();
        let stop = Stop::after(GIVE_UP);
        let (source, room, stopped) = (self.source.clone(), width.saturating_sub(BAR_WIDTH), stop.clone());
        let thread = thread::Builder::new().name("mermaid".to_owned()).stack_size(STACK).spawn(move || {
            let drawing = quietly(|| mermaid::draw(&source, room, &stopped));
            // Nobody listens any more once the width changed or the wait was given up.
            let _ = sender.send(drawing.unwrap_or(Err(Undrawn::Failed)));
        });
        self.state = match thread {
            Ok(_) => State::Drawing { answer, since: Instant::now(), stop },
            Err(_) => State::Undrawn(Undrawn::Failed),
        };
    }

    /// Take the drawing if it is ready by `deadline`. True when there is news.
    pub(super) fn settle(&mut self, deadline: Instant) -> bool {
        let State::Drawing { answer, since, stop } = &self.state else { return false };
        let wait = deadline.saturating_duration_since(Instant::now());
        self.state = match answer.recv_timeout(wait) {
            Ok(Ok(rows)) => State::Drawn(rows),
            Ok(Err(reason)) => State::Undrawn(reason),
            Err(RecvTimeoutError::Disconnected) => State::Undrawn(Undrawn::Failed),
            Err(RecvTimeoutError::Timeout) if since.elapsed() < GIVE_UP => return false,
            Err(RecvTimeoutError::Timeout) => {
                stop.stop();
                State::Undrawn(Undrawn::Slow)
            }
        };
        true
    }

    pub(super) fn is_drawing(&self) -> bool {
        matches!(self.state, State::Drawing { .. })
    }

    /// Whether the drawing is what the block shows.
    pub(super) fn is_shown(&self) -> bool {
        matches!(self.state, State::Drawn(_)) && !self.source_picked && !self.source_revealed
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
                (self.source_picked, self.source_revealed) = (false, false);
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
        let quiet = Style::new().fg(palette().code_comment);
        let rows = drawing.iter().map(|text| {
            let mut spans = vec![Span::styled(BAR_PREFIX, quiet)];
            let chars: Vec<char> = text.chars().collect();
            for (index, &ch) in chars.iter().enumerate() {
                let beside =
                    |at: Option<usize>| at.and_then(|at| chars.get(at)).is_none_or(|c| !c.is_alphanumeric());
                // The points of a decision's diamond are drawn with these two.
                let point =
                    matches!(ch, '<' | '>') && beside(index.checked_sub(1)) && beside(Some(index + 1));
                let style = if is_line(ch) || point { quiet } else { Style::new() };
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
mod tests {
    use super::*;

    /// A renderer that never answers costs the wait it is given and no more; past the limit
    /// the block stays its source, at every width.
    #[test]
    fn a_drawing_that_never_comes_is_given_up_for_good() {
        let (_sender, answer) = channel();
        let since = Instant::now().checked_sub(GIVE_UP).unwrap_or_else(Instant::now);
        let mut diagram = Diagram {
            source: "flowchart LR\nA --> B".to_owned(),
            source_picked: false,
            source_revealed: false,
            width: 80,
            state: State::Drawing { answer, since, stop: Stop::after(GIVE_UP) },
        };
        assert!(diagram.settle(Instant::now()), "giving up is news");
        diagram.ask(60);
        assert!(!diagram.is_drawing(), "a hopeless diagram was tried again");
        assert!(diagram.rows().is_none(), "there is no drawing to show");
    }

    /// A panic in the renderer stays on its thread and reads as a failed drawing.
    #[test]
    #[allow(clippy::panic, reason = "the test is about a panicking renderer")]
    fn a_panicking_renderer_draws_nothing() {
        let outcome = thread::spawn(|| quietly(|| -> usize { panic!("renderer bug") })).join();
        assert!(matches!(outcome, Ok(None)), "the panic left the thread: {outcome:?}");
    }
}
