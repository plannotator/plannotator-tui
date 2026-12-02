//! The items of a top-level list, quote or definition list, or the rows of a top-level
//! table, as blocks of their own when [`Blocks`] splits that kind, and the items of the
//! lists nested in a list's items when it cuts lists [`Lists::Nested`].

use std::ops::Range;

use pulldown_cmark::Tag;

use super::{Block, BlockKind, Blocks, Cut, Lists, Opening, kind_of};

/// The items of the top-level block being walked, when it is a list, quote, definition
/// list or table its [`Blocks`] splits: each child of a list or quote, each definition list
/// term with its definitions, a table's header and each of its rows.
#[derive(Default)]
pub(super) struct Items {
    /// The block's kind; any other kind has no items.
    kind: Option<BlockKind>,
    /// The next number of an ordered list.
    number: Option<u64>,
    /// Whether text sits in a paragraph right in a list item: the parser's word that the
    /// list is loose.
    paragraphs: bool,
    /// Whether the items of lists nested in the items are items too ([`Lists::Nested`]).
    nests: bool,
    /// For each tag open inside the block, whether it and every tag around it is a list or
    /// an item: an item opened under only those is a nested item.
    lists_around: Vec<bool>,
    children: Vec<Item>,
    /// Where the parser ends the block's last child.
    last: Option<usize>,
}

struct Item {
    start: usize,
    /// Where the last text, code or other content inside the item ends. A container's own
    /// end may run on over blank lines and the next line's `>`.
    content: Option<usize>,
    opening: Opening,
    /// How many lists it sits in below the top-level one.
    depth: usize,
}

impl Items {
    /// The items of the top-level block `tag` opens, cut as `blocks` says.
    pub(super) fn of(tag: &Tag<'_>, blocks: Blocks) -> Self {
        let kind = Some(kind_of(tag)).filter(|kind| match kind {
            BlockKind::List => blocks.lists != Lists::Whole,
            BlockKind::BlockQuote => blocks.quotes == Cut::Split,
            BlockKind::DefinitionList => blocks.definitions == Cut::Split,
            BlockKind::Table => blocks.tables == Cut::Split,
            _ => false,
        });
        let number = match tag {
            Tag::List(start) => *start,
            _ => None,
        };
        let nests = kind == Some(BlockKind::List) && blocks.lists == Lists::Nested;
        Self {
            kind,
            number,
            paragraphs: false,
            nests,
            lists_around: Vec::new(),
            children: Vec::new(),
            last: None,
        }
    }

    /// A child of the block opens at `range`.
    pub(super) fn start(&mut self, tag: &Tag<'_>, range: &Range<usize>) {
        self.last = Some(range.end);
        let opening = match (self.kind, tag) {
            (Some(BlockKind::List), Tag::Item) => match self.number.as_mut() {
                Some(next) => {
                    *next += 1;
                    Opening::Number(*next - 1)
                }
                None => Opening::Plain,
            },
            (Some(BlockKind::BlockQuote), _)
            | (Some(BlockKind::DefinitionList), Tag::DefinitionListTitle)
            | (Some(BlockKind::Table), Tag::TableHead | Tag::TableRow) => Opening::Plain,
            // A term's definitions belong to the term.
            _ => {
                self.inside(Some(tag), range);
                return;
            }
        };
        self.children.push(Item { start: range.start, content: None, opening, depth: 0 });
        self.inside(Some(tag), range);
    }

    /// A tag opens inside the block.
    pub(super) fn enter(&mut self, tag: &Tag<'_>) {
        let around = self.lists_around.last().copied().unwrap_or(true);
        self.lists_around.push(around && matches!(tag, Tag::List(_) | Tag::Item));
    }

    /// A tag inside the block closes.
    pub(super) fn leave(&mut self) {
        self.lists_around.pop();
    }

    /// A tag opens at `range` below a child of the block: an item of a list nested in an
    /// item is one of the block's items when its lists are cut [`Lists::Nested`].
    pub(super) fn nested(&mut self, tag: &Tag<'_>, range: &Range<usize>) {
        let in_lists = self.lists_around.iter().all(|&list| list);
        if self.nests && in_lists && matches!(tag, Tag::Item) {
            let depth = self.lists_around.len() / 2;
            self.children.push(Item { start: range.start, content: None, opening: Opening::Plain, depth });
        }
    }

    /// A grandchild of the block opens: a paragraph right in a list item makes the list loose.
    pub(super) fn inner(&mut self, tag: &Tag<'_>) {
        if self.kind == Some(BlockKind::List) && matches!(tag, Tag::Paragraph) {
            self.paragraphs = true;
        }
    }

    /// An event at `range` inside the block's current child: a tag it opens, or `None` for
    /// text, code, a rule and the like.
    pub(super) fn inside(&mut self, tag: Option<&Tag<'_>>, range: &Range<usize>) {
        let container = matches!(
            tag,
            Some(
                Tag::List(_)
                    | Tag::Item
                    | Tag::BlockQuote(_)
                    | Tag::DefinitionList
                    | Tag::DefinitionListDefinition
                    | Tag::FootnoteDefinition(_)
            )
        );
        if let Some(item) = self.children.last_mut().filter(|_| !container) {
            item.content = Some(item.content.map_or(range.end, |end| end.max(range.end)));
        }
    }

    /// A rule or HTML directly inside a quote is one of its items.
    pub(super) fn leaf(&mut self, range: &Range<usize>) {
        if self.kind == Some(BlockKind::BlockQuote) {
            self.children.push(Item {
                start: range.start,
                content: Some(range.end),
                opening: Opening::Plain,
                depth: 0,
            });
        }
    }

    /// Where a definition list that opened at `start` and that the parser closed at `end`
    /// really ends: where its last definition does, whatever that ends in. The parser closes
    /// the list only once it has read the paragraph after it, and gives that paragraph's end.
    /// Any other block ends at `end`.
    pub(super) fn end(&self, kind: BlockKind, start: usize, end: usize) -> usize {
        match (kind, self.last) {
            (BlockKind::DefinitionList, Some(last)) => last.clamp(start, end),
            _ => end,
        }
    }

    /// The block's items, when it has more than one: each from the start of its first line,
    /// so its text keeps the marker or `>` before it and parses as the same kind of block,
    /// to the end of its content.
    pub(super) fn blocks(&self, source: &str, whole: &Block) -> Option<Vec<Block>> {
        // An item that opens on its parent's line, as `- - a` does, is part of its parent.
        // The parser may open a nested item on a line above its marker's, before a tab: it
        // starts on its marker's line.
        let mut children: Vec<(&Item, Option<usize>)> = Vec::new();
        let mut starts: Vec<usize> = Vec::new();
        for item in &self.children {
            let marker = if item.depth > 0 { past_blanks(source, item.start) } else { item.start };
            let start = line_start(source, marker).max(whole.range.start);
            match children.last_mut() {
                Some((_, content)) if starts.last().is_some_and(|&before| start <= before) => {
                    *content = (*content).max(item.content);
                }
                _ => {
                    children.push((item, item.content));
                    starts.push(start);
                }
            }
        }
        if children.len() < 2 {
            return None;
        }
        let ends: Vec<usize> = children
            .iter()
            .zip(&starts)
            .enumerate()
            .map(|(index, ((_, content), &start))| {
                let next = starts.get(index + 1).copied().unwrap_or(whole.range.end);
                // A term keeps its definitions up to the next term, whatever they end in: a
                // link's reference, an empty quote, a lone `:`. An empty item is its marker line.
                let end = match self.kind {
                    Some(BlockKind::DefinitionList) => next,
                    _ => content.unwrap_or_else(|| line_end(source, start)),
                };
                let end = end.clamp(start, next);
                source.get(start..end).map_or(end, |text| start + text.trim_end_matches(['\n', '\r']).len())
            })
            .collect();
        // The renderer starts each item of a list and each term of a definition list on the
        // line after the one before, tight or loose: no row between them. A table's rows are
        // its lines shared out. A quote's blocks keep the row between them.
        let joined =
            matches!(self.kind, Some(BlockKind::List | BlockKind::DefinitionList | BlockKind::Table));
        let blocks = children.iter().zip(starts.iter().zip(&ends)).enumerate().map(
            |(index, ((item, _), (&start, &end)))| Block {
                range: start..end,
                kind: whole.kind,
                opening: item.opening.clone(),
                top: whole.top,
                top_start: whole.range.start,
                joined: index > 0 && joined,
                loose: self.paragraphs,
                depth: item.depth,
            },
        );
        Some(blocks.collect())
    }
}

/// The first byte from `at` on that is not a space, a tab or a line break.
fn past_blanks(source: &str, at: usize) -> usize {
    let rest = source.get(at..).unwrap_or_default();
    at + rest.len() - rest.trim_start_matches([' ', '\t', '\n', '\r']).len()
}

fn line_start(source: &str, at: usize) -> usize {
    source.get(..at).and_then(|before| before.rfind('\n')).map_or(0, |newline| newline + 1)
}

fn line_end(source: &str, at: usize) -> usize {
    source.get(at..).and_then(|after| after.find('\n')).map_or(source.len(), |newline| at + newline)
}
