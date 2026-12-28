//! Application state. Input handling lives in `input`, drawing in `draw`; this module owns
//! the data they share and the operations that change it.

mod approve;
mod archive_view;
#[cfg(test)]
mod diagram_tests;
mod diagrams;
mod disk;
mod doc_search;
#[cfg(test)]
mod doc_size_tests;
mod drag;
#[cfg(test)]
mod drag_tests;
mod draw;
mod editor;
mod feedback;
mod file_search;
mod global;
#[cfg(test)]
mod global_tests;
mod header;
mod images;
mod input;
mod menu;
mod no_reply;
#[cfg(test)]
mod notes_rail_tests;
mod pi_target;
mod pick;
mod prompt;
#[cfg(test)]
mod prompt_tests;
mod rail_place;
mod replies;
mod review;
#[cfg(test)]
mod review_test_support;
mod selection;
mod send;
mod status;
#[cfg(test)]
mod step_tests;
#[cfg(test)]
mod tests;
mod viewport;
mod writing;
#[cfg(test)]
mod writing_tests;

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use plannotator_tui_schema::{DocumentSource, Kind, Provenance};
use ratatui::layout::Rect;

use crate::config::UiConfig;
use crate::delivery::Delivery;
use crate::doc::Document;
use crate::gate::{Decision, Gate};
use crate::keys::{Action, Keymap};
use crate::layout::DocLayout;
use crate::store::{Location, Store};
use crate::tree::Tree;
use crate::workspace_paths;
use selection::Selection;
use send::SendState;

/// Width of the marker column left of the document.
pub(super) const GUTTER: u16 = 2;

/// Toolbar items in display order: (glyph, label, key, kind).
const TOOLBAR: [(&str, &str, Action, Kind); 3] = [
    ("👍", "looks good", Action::LooksGood, Kind::LooksGood),
    ("💬", "comment", Action::Comment, Kind::Comment),
    ("✗", "delete", Action::Delete, Kind::Delete),
];

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    Browse,
    /// Typing a comment for the pending selection.
    Compose,
    /// Typing a comment on the whole document.
    ComposeGlobal,
    /// Editing the body of an existing annotation (by id).
    Edit(String),
    /// Typing the path of an image to attach to an annotation (by id).
    AttachImage(String),
    /// Quit was asked for while feedback is unsent; the footer asks first.
    ConfirmQuit,
    /// `clear-all` was pressed; the footer asks before every note on the document goes.
    ConfirmClearAll,
    /// Choosing which of the agent's recent messages to review.
    Pick,
    /// Quick Open: finding a file in the folder by name.
    FileSearch,
    /// Typing a search of the open document in the footer.
    Search,
    /// Restoring annotations from finished file reviews.
    Archive,
    /// The header's Review menu is open over a file or folder review.
    ReviewMenu,
    /// Choosing which agent Send goes to: a Pi session, or an agent in a Herdr pane.
    PickTarget,
}

/// Which pane keyboard input goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Tree,
    Document,
    Rail,
}

/// Screen geometry captured during the last draw, for hit-testing input.
#[derive(Debug, Default, Clone)]
struct Geometry {
    /// The whole frame: a mouse report outside it is ignored (`ui::drag::on_screen`).
    screen: Rect,
    tree: Rect,
    doc: Rect,
    /// The app's columns, as the tree's automatic showing reads them.
    width: u16,
    /// The most columns the document's text could have: what the tree and the rail leave.
    column_room: u16,
    /// The columns the compose box wrapped its text to this frame; zero when it is not open.
    compose_wrap: usize,
    /// Toolbar rect and the column span of each item, in screen coordinates.
    toolbar: Option<(Rect, [Range<u16>; 3])>,
    /// Screen rects of the rail bubbles drawn last frame, with their annotation ids.
    bubbles: Vec<(Rect, String)>,
    /// The header's Send button; `None` when the header was too narrow for it.
    send_button: Option<Rect>,
    /// The header's Approve button; only a gated review draws it.
    approve_button: Option<Rect>,
    /// The header's Review button; only file and folder reviews draw it.
    review_button: Option<Rect>,
    undo_button: Option<Rect>,
    /// The Review menu drawn last frame and its rows, with their action index.
    menu: Option<Rect>,
    menu_rows: Vec<(Rect, usize)>,
    archive_rows: Vec<(Rect, usize)>,
    /// Picker rows drawn last frame, with their candidate index.
    pick_rows: Vec<(Rect, usize)>,
    /// Quick Open result rows drawn last frame, with their position in the results.
    search_rows: Vec<(Rect, usize)>,
}

/// A finished selection waiting for an action.
#[derive(Debug, Clone)]
struct Pending {
    range: Range<usize>,
    /// Document (row, col) where the selection starts; anchors the toolbar and compose box.
    at: (usize, usize),
    /// Whether leaving the comment box comes back to the toolbar. A block comment opened
    /// straight from the document never showed one.
    has_toolbar: bool,
}

/// Everything about the open document; swapped wholesale when the tree switches files.
#[derive(Debug)]
struct Open {
    source: DocumentSource,
    doc: Document,
    layout: DocLayout,
    store: Store,
    /// The file's size and mtime when it was loaded; `None` for anything but a readable file.
    disk: Option<disk::DiskStamp>,
    /// The last change on disk the footer already reported, so it is said once.
    disk_noticed: Option<disk::DiskStamp>,
    /// The rendered text, indexed the first time `/` is pressed on this document.
    search_index: Option<crate::doc_search::Index>,
    /// The search the document shows; it belongs to this document alone.
    search: Option<doc_search::Search>,
    /// Where the block selected when `J` joined its list, quote or table starts, so `K`
    /// selects that part again.
    joined_at: Option<usize>,
}

impl Open {
    fn new(source: DocumentSource, width: usize, data_dir: &Path, project: &str) -> Result<Self> {
        let disk = disk::DiskStamp::of_source(&source.provenance);
        let doc = Document::of(&source);
        let layout = DocLayout::start(&doc, width);
        let store = match (&source.provenance, source.transient) {
            (Provenance::File { path }, false) => {
                Store::load(&Location::for_file(data_dir, project, path), &doc)?
            }
            _ => Store::transient(),
        };
        Ok(Self {
            source,
            doc,
            layout,
            store,
            disk,
            disk_noticed: None,
            search_index: None,
            search: None,
            joined_at: None,
        })
    }
}

use crate::ui::compose::Compose;

#[allow(clippy::struct_excessive_bools, reason = "independent toggles, none of them a state machine")]
pub(crate) struct App {
    open: Open,
    /// Where annotations are stored and how this folder is named there.
    data_dir: PathBuf,
    project: String,
    /// Present in folder mode.
    tree: Option<Tree>,
    /// Present while Quick Open is showing.
    file_search: Option<file_search::FileSearch>,
    /// Present while the search prompt is open.
    search_prompt: Option<doc_search::Prompt>,
    tree_cursor: usize,
    /// First tree row drawn; follows `tree_cursor` so the selected row stays visible.
    tree_scroll: usize,
    /// `t` toggles; `None` means "automatic by width".
    tree_visible: Option<bool>,
    delivery: Box<dyn Delivery>,
    /// The target the review started with, while Send goes to an agent picked instead.
    start_delivery: Option<Box<dyn Delivery>>,
    /// This review's registry entry and note listener, in an interactive review.
    pi_link: Option<crate::pi::link::Link>,
    agent_picker: pi_target::AgentPicker,
    /// Where the picker looks for agents, and whether Send asks which one first.
    reach: crate::ui::agent_picker::Reach,
    /// What to send once the picker that Send opened has a choice.
    pick_then: Option<send::PickThen>,
    send_state: SendState,
    last_send: crate::ui::send_button::LastSend,
    /// What ending the review means; `Gate::Off` unless `--gate` or `--json` asked for a
    /// decision.
    pub(crate) gate: Gate,
    /// How a gated review ended, once it has; quitting without one is a dismissal.
    decision: Option<Decision>,
    folder_counts: HashMap<PathBuf, feedback::ReviewCounts>,
    /// Annotated files the folder counts could not read, in `review_files` order.
    unreadable_files: Vec<PathBuf>,
    undo_archive: Vec<review::ArchivedBatch>,
    archive_items: Vec<review::ArchivedItem>,
    archive_cursor: usize,
    /// The highlighted row of the Review menu.
    menu_cursor: usize,
    focus: Focus,
    scroll: usize,
    selected: usize,
    selection: Option<Selection>,
    pending: Option<Pending>,
    /// Keyboard cursor for visual selection, in document (row, col).
    cursor: (usize, usize),
    /// `i`: the cursor moves by row without selecting, so `v` can start mid-block.
    roam: bool,
    /// Index into the notes the rail lists (`Store::listed`).
    rail_cursor: usize,
    /// Whether the rail shows: `[ui] notes_rail`, the last session's choice, `toggle-notes`.
    notes_rail: crate::notes_rail::NotesRail,
    mode: Mode,
    /// `last`: the agent's recent replies, newest first, each with the prompt it answers, and
    /// the picker's cursor.
    candidates: Vec<plannotator_tui_hosts::Reply>,
    pick_cursor: usize,
    /// Minutes east of UTC used to draw message times. Pinned in tests so the picker
    /// renders the same on any machine.
    clock_offset: i32,
    /// The candidate currently on screen, and the one Esc goes back to.
    pick_open: usize,
    pick_return: usize,
    /// Documents already built for candidates. Previewing swaps `open`, and a reply
    /// review's annotations live only in memory, so the one being left is kept here
    /// rather than dropped.
    pick_cache: HashMap<usize, Open>,
    message_host: String,
    /// The transcript path, for the archive's `transcript`; never the session id.
    message_transcript: String,
    /// The host-assigned session id, for the archive's `session`; never a path.
    message_session: Option<String>,
    /// `last` on a session with no reply yet: the pane's recent output, which `show-screen`
    /// puts in place of the page that says so (`no_reply`). Gone once shown.
    no_reply_screen: Option<DocumentSource>,
    /// Set for a terminal review: the offsets of line breaks the wrapper inserted inside a
    /// token. Feedback quotes rejoin them and carry no line labels.
    terminal_breaks: Option<Vec<usize>>,
    compose: Compose,
    /// Whether the terminal reports Shift+Enter distinctly (kitty keyboard protocol).
    pub(super) shift_enter: bool,
    pub(crate) keys: Keymap,
    /// `$VISUAL` or `$EDITOR`, read once at startup; `None` leaves `open-in-editor` asking
    /// for one.
    pub(crate) editor: Option<String>,
    /// Set by `open-in-editor` for the event loop, which owns the terminal, to act on.
    editor_request: Option<crate::editor::EditorRequest>,
    /// `[ui]` from the config: the centered viewport and the document width.
    pub(crate) ui: UiConfig,
    /// The last primary-button press, for double-click detection.
    last_click: Option<(std::time::Instant, u16, u16)>,
    /// The pointer of the mouse selection being dragged (`drag`).
    mouse_drag: Option<drag::MouseDrag>,
    geometry: Geometry,
    /// Set once the document scrolls under an open text box.
    held: Option<writing::Held>,
    status: Option<String>,
    /// When the event loop last compared the open file with its copy on disk.
    disk_checked: Option<std::time::Instant>,
    frame_ms: f64,
    frame_max_ms: f64,
    /// Copy selections to the terminal clipboard (off for headless runs).
    pub(crate) clipboard: bool,
    /// The command that brings this review back after the terminal restarts; `None` for a
    /// run that should not come back (`program_resume`).
    pub(crate) resume: Option<crate::program_resume::Command>,
    pub(crate) quit: bool,
}

impl std::fmt::Debug for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("App")
            .field("source", &self.open.source.name)
            .field("project", &self.project)
            .finish_non_exhaustive()
    }
}

impl App {
    pub(crate) fn open(source: DocumentSource, width: usize, delivery: Box<dyn Delivery>) -> Result<Self> {
        let data_dir = workspace_paths::data_dir();
        let folder = match &source.provenance {
            Provenance::File { path } => path.parent().map_or_else(|| PathBuf::from("."), Path::to_path_buf),
            _ => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        };
        let project = workspace_paths::project_name(&folder);
        let open = Open::new(source, width, &data_dir, &project)?;
        let send_state = if open.store.all_delivered() { SendState::Sent } else { SendState::Ready };
        Ok(Self {
            open,
            data_dir,
            project,
            tree: None,
            file_search: None,
            search_prompt: None,
            tree_cursor: 0,
            tree_scroll: 0,
            tree_visible: None,
            delivery,
            start_delivery: None,
            pi_link: None,
            agent_picker: pi_target::AgentPicker::default(),
            reach: crate::ui::agent_picker::Reach::default(),
            pick_then: None,
            send_state,
            last_send: crate::ui::send_button::LastSend::None,
            gate: Gate::Off,
            decision: None,
            folder_counts: HashMap::new(),
            unreadable_files: Vec::new(),
            undo_archive: Vec::new(),
            archive_items: Vec::new(),
            archive_cursor: 0,
            menu_cursor: 0,
            focus: Focus::Document,
            scroll: 0,
            selected: 0,
            selection: None,
            pending: None,
            cursor: (0, 0),
            roam: false,
            rail_cursor: 0,
            notes_rail: crate::notes_rail::NotesRail::default(),
            mode: Mode::Browse,
            candidates: Vec::new(),
            pick_cursor: 0,
            clock_offset: pick::local_offset_minutes(),
            pick_open: 0,
            pick_return: 0,
            pick_cache: HashMap::new(),
            message_host: String::new(),
            message_transcript: String::new(),
            message_session: None,
            no_reply_screen: None,
            terminal_breaks: None,
            compose: Compose::default(),
            shift_enter: false,
            keys: Keymap::default(),
            editor: None,
            editor_request: None,
            ui: UiConfig::default(),
            last_click: None,
            mouse_drag: None,
            geometry: Geometry::default(),
            held: None,
            status: None,
            disk_checked: None,
            frame_ms: 0.0,
            frame_max_ms: 0.0,
            clipboard: false,
            resume: None,
            quit: false,
        })
    }

    /// Folder mode: a lazy tree on the left, the shallowest Markdown file open. A folder
    /// with none near the top opens on a placeholder so the tree is still browsable.
    pub(crate) fn open_folder(root: &Path, width: usize, delivery: Box<dyn Delivery>) -> Result<Self> {
        let mut tree = Tree::scan(root)?;
        let first = crate::tree::first_file_shallow(root, 2_000);
        let source = match &first {
            Some(path) => read_file(path)?,
            None => DocumentSource::new(
                format!(
                    "# {}\n\nNo Markdown file found near the top of this folder.\n\nPick one from the tree on the left: `Tab` focuses it, `Enter` opens a file or expands a folder.\n",
                    root.display()
                ),
                root.display().to_string(),
                true,
                Provenance::Stdin,
            ),
        };
        let mut app = Self::open(source, width, delivery)?;
        // The project is the folder's, not the first file's parent's.
        app.project = workspace_paths::project_name(root);
        if let Some(path) = &first {
            app.open = Open::new(read_file(path)?, width, &app.data_dir, &app.project)?;
        }
        app.refresh_counts(&mut tree);
        app.tree_cursor = first.as_deref().and_then(|p| tree.position(p)).unwrap_or(0);
        app.tree = Some(tree);
        app.refresh_review_counts();
        app.derive_send_state();
        Ok(app)
    }

    /// Recompute the tree's annotation counts from the records on disk.
    fn refresh_counts(&self, tree: &mut Tree) {
        let (data_dir, project) = (self.data_dir.clone(), self.project.clone());
        tree.set_counts(|path| Store::count_at(&Location::for_file(&data_dir, &project, path)));
    }

    /// Keep the tree's counts current after any annotation change.
    fn sync_tree_counts(&mut self) {
        if let Some(mut tree) = self.tree.take() {
            self.refresh_counts(&mut tree);
            self.tree = Some(tree);
        }
    }

    /// Whether the tree is drawn at `width` columns: explicit toggle wins, else by width.
    pub(super) fn tree_shown(&self, width: u16) -> bool {
        self.tree.is_some() && self.tree_visible.unwrap_or(width >= draw::TREE_MIN_TOTAL_WIDTH)
    }

    fn toggle_tree(&mut self, width: u16) {
        let shown = self.tree_shown(width);
        self.tree_visible = Some(!shown);
        if shown && self.focus == Focus::Tree {
            self.focus = Focus::Document;
        }
    }

    /// Show or hide dot-prefixed entries in the tree. A view choice only: annotations
    /// recorded for a file inside a hidden folder are part of the review either way, so
    /// what `E` sends and what the review counts add up to do not change here.
    fn toggle_tree_hidden(&mut self) -> Result<()> {
        let Some(mut tree) = self.tree.take() else { return Ok(()) };
        let selected = tree.rows.get(self.tree_cursor).map(|r| r.path.clone());
        let result = tree.set_show_hidden(!tree.show_hidden());
        self.refresh_counts(&mut tree);
        self.status = Some(
            if tree.show_hidden() { "hidden entries shown" } else { "hidden entries hidden" }.to_owned(),
        );
        // Keep the cursor on the same row where the relist still lists it.
        self.tree_cursor = selected
            .and_then(|path| tree.position(&path))
            .unwrap_or_else(|| self.tree_cursor.min(tree.rows.len().saturating_sub(1)));
        self.tree = Some(tree);
        result?;
        self.refresh_review_counts();
        self.derive_send_state();
        self.keep_tree_cursor_visible(usize::from(self.geometry.tree.height));
        Ok(())
    }

    /// Open the file under the tree cursor, or expand/collapse a directory.
    fn open_tree_selection(&mut self) -> Result<()> {
        let Some(row) = self.tree.as_ref().and_then(|t| t.rows.get(self.tree_cursor)) else { return Ok(()) };
        if row.is_dir {
            if let Some(mut tree) = self.tree.take() {
                let result = tree.toggle(self.tree_cursor);
                self.refresh_counts(&mut tree);
                self.tree = Some(tree);
                result?;
                self.refresh_review_counts();
                self.derive_send_state();
            }
            return Ok(());
        }
        let path = row.path.clone();
        self.open_file_path(&path)
    }

    /// Expand the folders above `path` and put the tree cursor on it, with the same count
    /// refresh an expanded directory gets. Folders the user had expanded stay expanded. The
    /// file is already open by now, so a folder that cannot be listed is only reported.
    fn reveal_in_tree(&mut self, path: &Path) {
        let Some(mut tree) = self.tree.take() else { return };
        let result = tree.reveal(path);
        self.refresh_counts(&mut tree);
        self.tree = Some(tree);
        match result {
            Ok(Some(index)) => self.tree_cursor = index,
            Ok(None) => {}
            Err(error) => self.status = Some(format!("showing {} in the tree: {error:#}", path.display())),
        }
        self.refresh_review_counts();
        self.derive_send_state();
        self.keep_tree_cursor_visible(usize::from(self.geometry.tree.height));
    }

    /// Open `path` in place of the current document. The new document is built first, so a
    /// file that cannot be read leaves the current one open.
    fn open_file_path(&mut self, path: &Path) -> Result<()> {
        if matches!(&self.open.source.provenance, Provenance::File { path: p } if p == path) {
            self.focus = Focus::Document;
            return Ok(());
        }
        let width = self.open.layout.width;
        self.open = Open::new(read_file(path)?, width, &self.data_dir, &self.project)?;
        self.update_open_review_counts();
        self.derive_send_state();
        self.scroll = 0;
        self.selected = 0;
        self.cursor = (0, 0);
        self.rail_cursor = 0;
        self.clear_selection();
        self.focus = Focus::Document;
        Ok(())
    }

    pub(crate) fn set_status(&mut self, status: String) {
        self.status = Some(status);
    }

    /// Say `notice` in the footer ahead of what it says already, as the screen opens.
    pub(crate) fn add_notice(&mut self, notice: String) {
        self.status = Some(match self.status.take() {
            Some(status) => format!("{notice} \u{b7} {status}"),
            None => notice,
        });
    }

    /// Mark this as a terminal review whose wrapper broke tokens at `breaks` (sorted).
    pub(crate) fn set_terminal_breaks(&mut self, breaks: Vec<usize>) {
        self.terminal_breaks = Some(breaks);
    }

    pub(crate) fn record_frame(&mut self, ms: f64) {
        self.frame_ms = if self.frame_ms == 0.0 { ms } else { self.frame_ms * 0.9 + ms * 0.1 };
        self.frame_max_ms = self.frame_max_ms.max(ms);
    }

    /// Annotate a source range: the rendered text is derived from the layout so the
    /// Workspaces web client can find it. Saved immediately.
    fn annotate(&mut self, range: Range<usize>, kind: Kind, body: String) -> Result<()> {
        self.open.layout.finish();
        let rendered = self.open.layout.rendered_in_range(&self.open.doc.source, &range);
        self.open.store.add(&self.open.doc, range, rendered, kind, body)?;
        self.mark_unsent();
        self.sync_tree_counts();
        Ok(())
    }

    /// Apply a toolbar action to the pending selection.
    fn act(&mut self, kind: Kind) -> Result<()> {
        let Some(pending) = self.pending.clone() else { return Ok(()) };
        match kind {
            Kind::Comment => {
                self.mode = Mode::Compose;
                self.compose = Compose::default();
            }
            Kind::LooksGood | Kind::Delete => {
                let placed = self.open.store.placed();
                let repeated = placed.iter().any(|p| p.kind() == kind && *p.range == pending.range);
                drop(placed);
                let outcome = if repeated {
                    "already saved"
                } else {
                    self.annotate(pending.range, kind, String::new())?;
                    "saved"
                };
                self.clear_selection();
                self.status = Some(format!("{} {outcome}", label(kind)));
            }
        }
        Ok(())
    }

    /// Apply `kind` to the whole selected block, with no toolbar in between.
    fn act_on_block(&mut self, kind: Kind) -> Result<()> {
        let (Some(block), Some(rendered)) =
            (self.open.doc.blocks.get(self.selected), self.open.layout.blocks.get(self.selected))
        else {
            return Ok(());
        };
        self.pending =
            Some(Pending { range: block.range.clone(), at: (rendered.first_row, 0), has_toolbar: false });
        self.act(kind)
    }

    /// `copy`: the waiting selection's source text to the clipboard. It stays selected.
    fn copy_pending(&mut self) {
        let Some(pending) = &self.pending else { return };
        let Some(text) = self.open.doc.source.get(pending.range.clone()) else { return };
        if self.clipboard {
            let _ = crate::delivery::Clipboard.deliver(text);
        }
        self.status = Some("copied".to_owned());
    }

    /// Begin editing the body of the annotation under the rail cursor.
    fn edit_selected_annotation(&mut self) {
        let listed = self.open.store.listed();
        let Some(target) = listed.get(self.rail_cursor) else { return };
        self.compose = Compose::with_text(&target.body);
        self.mode = Mode::Edit(target.id.clone());
    }

    fn remove_selected_annotation(&mut self) -> Result<()> {
        let id = self.open.store.listed().get(self.rail_cursor).map(|note| note.id.clone());
        let Some(id) = id else { return Ok(()) };
        if self.open.store.remove(&id)? {
            self.mark_unsent();
            self.status = Some("annotation removed".into());
            self.rail_cursor = self.rail_cursor.min(self.open.store.listed().len().saturating_sub(1));
            self.sync_tree_counts();
        }
        Ok(())
    }

    fn clear_selection(&mut self) {
        self.selection = None;
        self.pending = None;
    }

    fn select_block(&mut self, block: usize) {
        if self.open.doc.blocks.is_empty() {
            return;
        }
        self.clear_selection();
        self.roam = false;
        self.selected = block.min(self.open.doc.blocks.len() - 1);
        if let Some(rendered) = self.open.layout.blocks.get(self.selected) {
            self.cursor = (rendered.first_row, 0);
        }
        self.ensure_selected_visible();
    }

    /// Make the list, quote, definition list or table the selected block is part of one
    /// block, or with `split` cut it into its items as the config cuts a split one, until
    /// the document is closed. The selection stays on the text it was on: after a split, on
    /// the part it was on when the block was joined.
    fn recut_block(&mut self, split: bool) {
        let Some(range) = self.open.doc.blocks.get(self.selected).map(|block| block.range.clone()) else {
            return;
        };
        let cut = if split { self.open.doc.cut_of().split() } else { crate::doc::Blocks::WHOLE };
        if !self.open.doc.recut(self.selected, Some(cut)) {
            self.status = Some(if split { "nothing to split here" } else { "already one block" }.into());
            return;
        }
        self.open.layout.restart(&self.open.doc);
        self.open.search_index = None;
        self.open.store.resolve_all(&self.open.doc);
        let joined_at = self.open.joined_at.take().filter(|at| split && range.contains(at));
        let start = joined_at.unwrap_or(range.start);
        let blocks = &self.open.doc.blocks;
        let block = blocks.iter().position(|block| block.range.end > start).unwrap_or(0);
        let top = blocks.get(block).map(|block| block.top);
        let parts = blocks.iter().filter(|block| Some(block.top) == top).count();
        self.select_block(block);
        let (done, back) = if parts > 1 {
            (format!("split into {parts} blocks"), self.keys.labelled(Action::JoinBlock, "joins them"))
        } else {
            self.open.joined_at = Some(range.start);
            ("joined into one block".to_owned(), self.keys.labelled(Action::SplitBlock, "splits it"))
        };
        self.status = Some(match back {
            Some(back) => format!("{done} \u{b7} {back}"),
            None => done,
        });
    }

    fn ensure_selected_visible(&mut self) {
        let height = usize::from(self.geometry.doc.height.max(1));
        let Some(block) = self.open.layout.blocks.get(self.selected) else { return };
        let first = block.first_row;
        let last = first + block.rows.len().saturating_sub(1);
        if first < self.scroll {
            self.scroll = first.saturating_sub(1);
        } else if last >= self.scroll + height {
            self.scroll = (last + 2).saturating_sub(height).min(first);
        }
    }

    fn ensure_cursor_visible(&mut self) {
        let height = usize::from(self.geometry.doc.height.max(1));
        if self.cursor.0 < self.scroll {
            self.scroll = self.cursor.0;
        } else if self.cursor.0 >= self.scroll + height {
            self.scroll = self.cursor.0 + 1 - height;
        }
    }

    /// Wait for the background layout when the view, the cursor, the selected block or a
    /// pending selection lies past the rows laid out so far, as after a reload deep in a long
    /// document. A view near the top, as every document opens, does not wait.
    fn settle_layout_for_view(&mut self) {
        let height = usize::from(self.geometry.doc.height.max(1));
        let pending = self.pending.as_ref().map_or(0, |p| p.at.0 + 1);
        self.open.layout.finish_through((self.scroll + height).max(self.cursor.0 + 1).max(pending));
        if self.selected >= self.open.layout.blocks.len() {
            self.open.layout.finish();
        }
    }

    /// Add the background layout once it is ready, without waiting for it. True when it
    /// was added.
    pub(crate) fn poll_layout(&mut self) -> bool {
        self.open.layout.poll()
    }

    /// Whether part of the open document is still being laid out in the background.
    pub(crate) fn layout_pending(&self) -> bool {
        !self.open.layout.is_complete()
    }

    /// Take what the background work has ready, on every wake of the event loop: the rest
    /// of the layout (a panic there ends the app here), file search results, a change on
    /// disk, Pi notes, and the agent finder's answer; and a mouse selection held past the
    /// text's edge scrolls. True when the screen changed.
    pub(crate) fn poll_background(&mut self) -> bool {
        let mut changed = self.poll_layout();
        changed |= self.poll_diagrams();
        changed |= self.poll_file_search();
        changed |= self.poll_disk();
        changed |= self.poll_pi();
        changed |= self.reach.poll();
        changed |= self.step_at_edge(std::time::Instant::now());
        changed
    }

    /// Whether background work the screen will show is still running. The event loop
    /// cannot be woken by it, so it checks more often until it lands.
    pub(crate) fn background_pending(&self) -> bool {
        self.file_search_scanning()
            || self.layout_pending()
            || (self.open.layout.is_drawing() && self.may_place_diagrams())
            || self.reach.looking()
    }

    /// The footer took rows from a document `old_height` tall: scroll just enough to keep what
    /// the keys act on in view. Anything already off screen stays there, so a reader who
    /// scrolled away is not pulled back.
    fn keep_focus_in_view(&mut self, old_height: u16) {
        let height = usize::from(self.geometry.doc.height.max(1));
        let row = match &self.pending {
            Some(pending) => pending.at.0,
            None if self.roam || self.selection.is_some_and(|s| s.dragging) => self.cursor.0,
            None => {
                let Some(block) = self.open.layout.blocks.get(self.selected) else { return };
                block.first_row + block.rows.len().saturating_sub(1)
            }
        };
        if row >= self.scroll + height && row < self.scroll + usize::from(old_height) {
            self.scroll = row + 1 - height;
        }
    }

    fn scroll_by(&mut self, delta: i64) {
        let height = usize::from(self.geometry.doc.height.max(1));
        // The clamp needs the document's real end, not the end of the rows ready so far.
        let wanted = (self.scroll as i64 + delta).max(0) as usize;
        self.open.layout.finish_through(wanted + height);
        let max = self.open.layout.total_rows.saturating_sub(height);
        self.scroll = (self.scroll as i64 + delta).clamp(0, max as i64) as usize;
    }

    /// Page the document the way vim's ctrl+d / ctrl+u do: the selection moves as far as
    /// the view, so the next block key continues from what is on screen. The mouse wheel
    /// keeps `scroll_by`, which moves the view alone.
    fn page_by(&mut self, delta: i64) {
        if delta == 0 {
            // A one-row pane pages by nothing; leave the selection where it is.
            return;
        }
        let before = self.scroll;
        self.scroll_by(delta);
        if self.scroll == before {
            // Already at an edge: select the edge block, as vim puts the cursor there.
            let edge = if delta > 0 { self.open.doc.blocks.len().saturating_sub(1) } else { 0 };
            self.select_block(edge);
            return;
        }
        let blocks = &self.open.layout.blocks;
        let Some(from) = blocks.get(self.selected).map(|b| b.first_row) else { return };
        let height = usize::from(self.geometry.doc.height.max(1));
        let view = self.scroll..self.scroll + height;
        let target = (from as i64 + delta).clamp(view.start as i64, view.end as i64 - 1) as usize;
        // The block that owns the target row, or the next one when the target is a gap row.
        // A tall block that starts above the view still counts while any of it is on screen.
        let on_screen = |b: &crate::layout::RenderedBlock| {
            b.first_row < view.end && b.first_row + b.rows.len().max(1) > view.start
        };
        let owner = blocks.partition_point(|b| b.first_row <= target);
        let block = match owner.checked_sub(1) {
            Some(i) if blocks.get(i).is_some_and(|b| b.first_row + b.rows.len().max(1) > target) => i,
            _ => owner,
        };
        if blocks.get(block).is_some_and(on_screen) {
            let scroll = self.scroll;
            self.select_block(block);
            // select_block may nudge the view to fit a tall block; the page owns it here.
            self.scroll = scroll;
        }
    }

    fn tree_len(&self) -> usize {
        self.tree.as_ref().map_or(0, |t| t.rows.len())
    }

    /// Scroll the tree by `delta` rows without moving its cursor (mouse wheel over the tree).
    fn tree_scroll_by(&mut self, delta: i64) {
        let height = usize::from(self.geometry.tree.height.max(1));
        let max = self.tree_len().saturating_sub(height);
        self.tree_scroll = (self.tree_scroll as i64 + delta).clamp(0, max as i64) as usize;
    }

    /// Move the tree's window so `tree_cursor` is inside its `height` visible rows.
    fn keep_tree_cursor_visible(&mut self, height: usize) {
        if height == 0 {
            return;
        }
        if self.tree_cursor < self.tree_scroll {
            self.tree_scroll = self.tree_cursor;
        } else if self.tree_cursor >= self.tree_scroll + height {
            self.tree_scroll = self.tree_cursor + 1 - height;
        }
        self.tree_scroll = self.tree_scroll.min(self.tree_len().saturating_sub(height));
    }

    /// Re-read the document from its provenance and re-resolve every annotation.
    fn reload(&mut self) -> Result<()> {
        let Provenance::File { path } = &self.open.source.provenance else {
            self.status = Some("not a file; nothing to reload".into());
            return Ok(());
        };
        let path = path.clone();
        let disk = disk::DiskStamp::of(&path);
        self.open.source = read_file(&path)?;
        self.open.disk = disk;
        self.open.disk_noticed = None;
        self.open.doc = self.open.doc.reparse(self.open.source.content.clone());
        self.open.layout.reveal_source(None);
        self.open.layout.restart(&self.open.doc);
        self.open.search_index = None;
        self.open.search = None;
        self.open.joined_at = None;
        self.open.store =
            Store::load(&Location::for_file(&self.data_dir, &self.project, &path), &self.open.doc)?;
        self.refresh_review_counts();
        self.derive_send_state();
        self.sync_tree_counts();
        self.clear_selection();
        self.selected = self.selected.min(self.open.doc.blocks.len().saturating_sub(1));
        let mut status = format!("reloaded · {} orphaned", self.open.store.orphans());
        if let Some(note) = self.unreadable_note() {
            status = format!("{status} · {note}");
        }
        self.status = Some(status);
        Ok(())
    }

    // ----- headless helpers (bench, snapshot, scripting) -----------------------------

    /// Annotate a whole block by index.
    pub(crate) fn add_block_annotation(&mut self, block: usize, kind: Kind, body: String) -> Result<()> {
        let range = self.open.doc.blocks.get(block).map(|b| b.range.clone());
        let range = range.ok_or_else(|| {
            anyhow::anyhow!("block {block} out of range ({} blocks)", self.open.doc.blocks.len())
        })?;
        self.annotate(range, kind, body)
    }

    /// Annotate the first occurrence of `quote` in the source.
    #[cfg(test)]
    pub(crate) fn add_quote_annotation(&mut self, quote: &str, kind: Kind, body: String) -> Result<()> {
        self.add_quote_annotation_at(quote, 1, kind, body)
    }

    /// Annotate the `occurrence`-th (1-based) occurrence of `quote` in the source, counting
    /// non-overlapping matches.
    pub(crate) fn add_quote_annotation_at(
        &mut self,
        quote: &str,
        occurrence: usize,
        kind: Kind,
        body: String,
    ) -> Result<()> {
        let source = &self.open.doc.source;
        let Some((start, _)) = source.match_indices(quote).nth(occurrence.saturating_sub(1)) else {
            let found = source.match_indices(quote).count();
            if found == 0 {
                anyhow::bail!("quote not found: {quote:?}");
            }
            anyhow::bail!("occurrence {occurrence} of {quote:?} not found: it appears {found} time(s)");
        };
        self.annotate(start..start + quote.len(), kind, body)
    }

    pub(crate) fn describe_blocks(&mut self) -> Vec<String> {
        self.open.layout.finish();
        self.open
            .doc
            .blocks
            .iter()
            .zip(&self.open.layout.blocks)
            .enumerate()
            .map(|(i, (block, rendered))| {
                let first = self.open.doc.block_text(i).lines().next().unwrap_or("");
                let head: String = first.chars().take(60).collect();
                format!("{i:4} {:<10} row {:>5}  {head}", format!("{:?}", block.kind), rendered.first_row)
            })
            .collect()
    }

    /// Scroll and select the first visible block.
    pub(crate) fn scroll_for_snapshot(&mut self, delta: i64) {
        self.open.layout.finish();
        self.scroll_by(delta);
        if let Some(block) = self.open.layout.block_at_row(self.scroll) {
            self.selected = block;
        }
    }

    /// Simulate a finished drag over the first occurrence of `quote`.
    pub(crate) fn select_quote_for_snapshot(&mut self, quote: &str) -> Result<()> {
        let start =
            self.open.doc.source.find(quote).ok_or_else(|| anyhow::anyhow!("quote not found: {quote:?}"))?;
        let range = start..start + quote.len();
        self.open.layout.finish();
        self.open.layout.reveal_source(self.open.doc.block_containing(start));
        let cells = self.open.layout.blocks.iter().flat_map(|b| {
            b.rows.iter().enumerate().flat_map(move |(ri, row)| {
                row.cells.iter().enumerate().map(move |(col, cell)| ((b.first_row + ri, col), *cell))
            })
        });
        let hits: Vec<_> =
            cells.filter(|(_, cell)| cell.is_some_and(|o| range.contains(&o))).map(|(pos, _)| pos).collect();
        let first = *hits.first().ok_or_else(|| anyhow::anyhow!("quote is not rendered"))?;
        let last = hits.last().copied().unwrap_or(first);
        self.selection = Some(Selection::finished(first, last));
        self.finish_selection();
        Ok(())
    }
}

fn read_file(path: &Path) -> Result<DocumentSource> {
    let content = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(DocumentSource::file(PathBuf::from(path), content))
}

fn label(kind: Kind) -> &'static str {
    match kind {
        Kind::Comment => "comment",
        Kind::LooksGood => "looks good",
        Kind::Delete => "delete this",
    }
}

fn glyph(kind: Kind) -> &'static str {
    match kind {
        Kind::Comment => "💬",
        Kind::LooksGood => "👍",
        Kind::Delete => "✗",
    }
}
