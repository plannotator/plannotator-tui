//! Mermaid source to a drawing in box characters. The one place that knows the renderer
//! (`merman`): everything else sees rows of text, or why there are none.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use merman::ascii::{AsciiLayoutProfile, AsciiRenderOptions, AsciiViewportPolicy, OverflowPolicy};
use merman::{AsciiRequest, OperationControl, RenderError, RenderOutput, RenderRequest, Renderer};
use unicode_width::UnicodeWidthStr as _;

/// Why a diagram shows as its source, in words for the footer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Undrawn {
    /// The narrowest drawing found takes `needs` columns of `has`.
    TooWide { needs: usize, has: usize },
    /// A type of diagram that is not drawn, or a mistake in the source.
    Rejected(String),
    /// Not done in time.
    Slow,
    /// The renderer panicked, or its thread did not start.
    Failed,
}

impl Undrawn {
    /// Whether a drawing `width` columns wide may still exist.
    pub(crate) fn may_fit(&self, width: usize) -> bool {
        matches!(self, Self::TooWide { has, .. } if width > *has)
    }
}

impl fmt::Display for Undrawn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooWide { needs, has } => {
                write!(f, "this diagram needs {needs} columns and the text has {has}")
            }
            Self::Rejected(reason) => write!(f, "can\u{2019}t draw this diagram: {reason}"),
            Self::Slow => f.write_str("this diagram takes too long to draw"),
            Self::Failed => f.write_str("drawing this diagram failed"),
        }
    }
}

/// Ends a drawing under way, or one not begun, when nobody waits for it any more.
#[derive(Debug, Clone)]
pub(crate) struct Stop(OperationControl, Arc<AtomicBool>);

impl Stop {
    pub(crate) fn new() -> Self {
        Self(OperationControl::new(), Arc::default())
    }

    pub(crate) fn stop(&self) {
        self.1.store(true, Ordering::Relaxed);
        self.0.cancel();
    }

    pub(crate) fn is_stopped(&self) -> bool {
        self.1.load(Ordering::Relaxed)
    }
}

/// Draw `source` in at most `width` columns and no longer than `limit`.
pub(crate) fn draw(source: &str, width: usize, stop: &Stop, limit: Duration) -> Result<Vec<String>, Undrawn> {
    let control = stop.0.clone().with_deadline(limit);
    // The renderer packs flowcharts and sequence diagrams into the width with `Auto`, and
    // refuses it for the other types.
    let text = match render(source, width, &control, AsciiLayoutProfile::Auto) {
        Err(Undrawn::Rejected(_)) => render(source, width, &control, AsciiLayoutProfile::Canonical)?,
        drawn => drawn?,
    };
    let mut rows: Vec<String> = text
        .lines()
        .map(|row| row.trim_end().replace(char::is_control, "\u{fffd}"))
        .skip_while(String::is_empty)
        .collect();
    while rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
    match rows.iter().map(|row| row.width()).max() {
        None => Err(Undrawn::Rejected("it is empty".to_owned())),
        Some(needs) if needs > width => Err(Undrawn::TooWide { needs, has: width }),
        Some(_) => Ok(rows),
    }
}

fn render(
    source: &str,
    width: usize,
    control: &OperationControl,
    layout: AsciiLayoutProfile,
) -> Result<String, Undrawn> {
    let request = AsciiRequest {
        options: AsciiRenderOptions::unicode().with_layout_profile(layout),
        viewport: AsciiViewportPolicy::with_max_width(width).overflow(OverflowPolicy::Allow),
        ..AsciiRequest::default()
    };
    match Renderer::new().render(RenderRequest::ascii(source, control.clone(), request)) {
        Ok(RenderOutput::Ascii(Some(output))) => Ok(output.text.clone()),
        Ok(_) => Err(Undrawn::Rejected("no diagram type on its first line".to_owned())),
        // Out of time, or stopped, when nobody reads the reason.
        Err(RenderError::Cancelled(_)) => Err(Undrawn::Slow),
        // The first line; the rest is detail for the diagram's author.
        Err(error) => Err(Undrawn::Rejected(
            error.to_string().lines().next().unwrap_or_default().replace(char::is_control, " "),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_out_of_time_is_slow_and_not_a_mistake_in_the_source() {
        for source in
            ["flowchart LR\n  A --> B", "sequenceDiagram\n  A->>B: Hi", "stateDiagram-v2\n  [*] --> Open"]
        {
            assert!(
                draw(source, 78, &Stop::new(), Duration::from_secs(60)).is_ok(),
                "{source:?} is not drawn at all"
            );
            let late = draw(source, 78, &Stop::new(), Duration::ZERO);
            assert_eq!(late, Err(Undrawn::Slow), "{source:?} out of time");
        }
    }
}
