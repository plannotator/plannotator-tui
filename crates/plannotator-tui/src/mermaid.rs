//! Mermaid source to a drawing in box characters. The one place that knows the renderer
//! (`merman`): everything else sees rows of text, or why there are none.

use std::fmt;
use std::time::Duration;

use merman::ascii::{AsciiLayoutProfile, AsciiRenderOptions, AsciiViewportPolicy, OverflowPolicy};
use merman::{AsciiRequest, OperationControl, RenderOutput, RenderRequest, Renderer};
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
    /// Whether another width may have a drawing.
    pub(crate) fn depends_on_width(&self) -> bool {
        matches!(self, Self::TooWide { .. })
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

/// Ends a drawing under way: at its deadline, or when nobody waits for it any more.
#[derive(Debug, Clone)]
pub(crate) struct Stop(OperationControl);

impl Stop {
    pub(crate) fn after(limit: Duration) -> Self {
        Self(OperationControl::new().with_deadline(limit))
    }

    pub(crate) fn stop(&self) {
        self.0.cancel();
    }
}

/// Draw `source` in at most `width` columns.
pub(crate) fn draw(source: &str, width: usize, stop: &Stop) -> Result<Vec<String>, Undrawn> {
    // The renderer packs flowcharts and sequence diagrams into the width with `Auto`, and
    // refuses it for the other types.
    let text = render(source, width, stop, AsciiLayoutProfile::Auto)
        .or_else(|_| render(source, width, stop, AsciiLayoutProfile::Canonical))
        .map_err(Undrawn::Rejected)?;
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

fn render(source: &str, width: usize, stop: &Stop, layout: AsciiLayoutProfile) -> Result<String, String> {
    let request = AsciiRequest {
        options: AsciiRenderOptions::unicode().with_layout_profile(layout),
        viewport: AsciiViewportPolicy::with_max_width(width).overflow(OverflowPolicy::Allow),
        ..AsciiRequest::default()
    };
    match Renderer::new().render(RenderRequest::ascii(source, stop.0.clone(), request)) {
        Ok(RenderOutput::Ascii(Some(output))) => Ok(output.text.clone()),
        Ok(_) => Err("no diagram type on its first line".to_owned()),
        // The first line; the rest is detail for the diagram's author.
        Err(error) => {
            Err(error.to_string().lines().next().unwrap_or_default().replace(char::is_control, " "))
        }
    }
}
