//! A task box inside a heading, or inside a definition list's term.
//!
//! `- [x] done` with `---` or `===` under it, indented into the item, makes the item's first
//! paragraph a setext heading, and the task box goes with it. `tui-markdown` 0.3.9 writes a
//! box into the line it is on, after that line's first span; a heading line has no span yet,
//! since house style hides the heading marker, and the renderer panics. The box is escaped in
//! the renderer's input instead, so it renders as the heading's first text. Decoration finds
//! it where the parser puts it in the source, as with any box, and draws it as one; it is
//! spelled the way alignment expects it (`[x]`, `[ ]`). `- [x] term` with `: definition` under
//! it puts the box in a term, whose line is as empty, and is escaped the same way.

use std::borrow::Cow;

use pulldown_cmark::{Event, Parser, Tag, TagEnd};

use crate::doc::parse_options;

/// `source` with every task box inside a heading or a term escaped.
pub(super) fn escape_boxes(source: &str) -> Cow<'_, str> {
    if !source.contains('[') {
        return Cow::Borrowed(source);
    }
    let mut heading = false;
    let mut boxes = Vec::new();
    for (event, range) in Parser::new_ext(source, parse_options()).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { .. } | Tag::DefinitionListTitle) => heading = true,
            Event::End(TagEnd::Heading(_) | TagEnd::DefinitionListTitle) => heading = false,
            Event::TaskListMarker(checked) if heading => {
                // The box's range may start with the spaces before it.
                let open = source.get(range.clone()).and_then(|text| text.find('['));
                if let Some(open) = open {
                    boxes.push((range.start + open, checked));
                }
            }
            _ => {}
        }
    }
    if boxes.is_empty() {
        return Cow::Borrowed(source);
    }
    let mut escaped = String::with_capacity(source.len() + boxes.len());
    let mut at = 0;
    for (open, checked) in boxes {
        escaped.push_str(source.get(at..open).unwrap_or_default());
        escaped.push_str(if checked { "\\[x]" } else { "\\[ ]" });
        at = open + "[x]".len();
    }
    escaped.push_str(source.get(at..).unwrap_or_default());
    Cow::Owned(escaped)
}
