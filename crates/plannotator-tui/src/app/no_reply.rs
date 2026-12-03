//! `last` on a session that has no reply yet: a short page that says so, with the agent pane's
//! recent output one key (`show-screen`) away when there is a pane to read.

use anyhow::Result;
use plannotator_tui_schema::{DocumentSource, Provenance};

use super::{App, Focus, Open};
use crate::delivery::Delivery;
use crate::keys::{Action, Keymap};

impl App {
    /// Open the page for `host`'s session, with `reason` (which transcript, and what it
    /// lacks) in the status line, so a wrong or stale path shows. `screen` is the pane's
    /// recent output, the document `show-screen` swaps in; `keys` names its key on the page.
    pub(crate) fn open_no_reply(
        host: &str,
        reason: String,
        screen: Option<DocumentSource>,
        keys: &Keymap,
        width: usize,
        delivery: Box<dyn Delivery>,
    ) -> Result<Self> {
        let key = screen.as_ref().map(|_| keys.hint(Action::ShowScreen)).filter(|key| !key.is_empty());
        let mut app = Self::open(no_reply_page(host, key.as_deref()), width, delivery)?;
        app.no_reply_screen = screen;
        app.status = Some(reason);
        Ok(app)
    }

    /// Put the pane's recent output in place of the page, as `last` shows it when it finds no
    /// transcript. Notes not sent yet would go with the page, so they keep it open.
    pub(super) fn show_screen(&mut self) -> Result<()> {
        if self.open.store.len() > 0 && !self.open.store.all_delivered() {
            self.status = Some("send or remove the notes on this page first".to_owned());
            return Ok(());
        }
        let Some(screen) = self.no_reply_screen.take() else { return Ok(()) };
        self.open = Open::new(screen, self.open.layout.width, &self.data_dir, &self.project)?;
        self.scroll = 0;
        self.selected = 0;
        self.cursor = (0, 0);
        self.rail_cursor = 0;
        self.clear_selection();
        self.focus = Focus::Document;
        self.derive_send_state();
        self.status = Some("showing the pane's recent output".to_owned());
        Ok(())
    }

    /// The page's key hint, while the page is open.
    pub(super) fn show_screen_hint(&self) -> Option<String> {
        self.no_reply_screen.as_ref().and_then(|_| self.keys.labelled(Action::ShowScreen, "pane output"))
    }
}

/// The page itself: transient, named for the host like `pi · screen`.
fn no_reply_page(host: &str, key: Option<&str>) -> DocumentSource {
    let instead = key
        .map_or_else(String::new, |key| format!(" Press `{key}` to see the pane's recent output instead."));
    DocumentSource::new(
        format!(
            "# This session has no reply yet\n\nThe agent has not written a reply in this session yet.{instead}\n\nOpen this again once the agent has replied.\n"
        ),
        format!("{host} · no reply yet"),
        true,
        Provenance::Stdin,
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, reason = "tests assert by panicking")]

    use plannotator_tui_schema::{DocumentSource, Provenance};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Cell;
    use ratatui::crossterm::event::{Event, KeyCode, KeyEvent};

    use super::App;
    use crate::delivery::Discard;
    use crate::keys::Keymap;

    /// What `locate::screen_fallback` returns for a pi pane.
    fn screen() -> DocumentSource {
        DocumentSource::new(
            "$ pi\n> hello\n".to_owned(),
            "pi · screen",
            true,
            Provenance::AgentMessage { host: "pi".to_owned(), session: None, message_id: None },
        )
    }

    fn page(screen: Option<DocumentSource>, keys: &Keymap) -> App {
        let reason = "transcript /s/new.jsonl does not exist yet".to_owned();
        let mut app = App::open_no_reply("pi", reason, screen, keys, 60, Box::new(Discard)).expect("opens");
        app.keys = keys.clone();
        app
    }

    fn draw(app: &mut App) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(100, 20)).expect("terminal");
        terminal.draw(|frame| app.draw(frame)).expect("draw");
        let buffer = terminal.backend().buffer();
        (0..buffer.area.height)
            .map(|y| (0..buffer.area.width).filter_map(|x| buffer.cell((x, y))).map(Cell::symbol).collect())
            .collect()
    }

    fn press(app: &mut App, c: char) {
        app.handle_event(&Event::Key(KeyEvent::from(KeyCode::Char(c)))).expect("key");
    }

    #[test]
    fn the_page_says_there_is_no_reply_yet_and_names_the_key_for_the_screen() {
        let mut app = page(Some(screen()), &Keymap::default());
        assert_eq!(app.open.source.name, "pi · no reply yet");
        let rows = draw(&mut app);
        let footer = rows.last().map_or("", String::as_str);
        assert!(
            footer.trim_start().starts_with("transcript /s/new.jsonl does not exist yet"),
            "the status names the transcript, so a wrong path shows: {footer:?}"
        );
        assert_eq!(
            app.open.source.content,
            "# This session has no reply yet\n\nThe agent has not written a reply in this session yet. Press `s` to see the pane's recent output instead.\n\nOpen this again once the agent has replied.\n"
        );
        assert!(app.open.store.is_transient(), "nothing about the page is written to disk");
    }

    #[test]
    fn without_a_screen_the_page_offers_no_key() {
        let mut app = page(None, &Keymap::default());
        assert!(!app.open.source.content.contains("Press"), "{}", app.open.source.content);
        let rows = draw(&mut app);
        assert!(!rows.iter().any(|row| row.contains("pane output")), "{rows:?}");
        press(&mut app, 's');
        assert_eq!(app.open.source.name, "pi · no reply yet", "s does nothing here");
    }

    #[test]
    fn the_key_swaps_the_page_for_the_screen_as_the_fallback_shows_it() {
        let mut app = page(Some(screen()), &Keymap::default());
        let rows = draw(&mut app);
        let help = rows.iter().rev().take(3).cloned().collect::<Vec<_>>().join("\n");
        assert!(help.contains("s pane output"), "the hints offer the key: {help}");

        press(&mut app, 's');
        assert_eq!(app.open.source, screen(), "the same document, label and provenance");
        assert_eq!(app.status.as_deref(), Some("showing the pane's recent output"));
        let rows = draw(&mut app);
        assert!(!rows.iter().any(|row| row.contains("pane output")), "the hint goes with the page: {rows:?}");
        press(&mut app, 's');
        assert_eq!(app.open.source, screen(), "pressed again, s changes nothing");
    }

    #[test]
    fn unsent_notes_on_the_page_keep_it_open_until_they_are_sent_or_removed() {
        let mut app = page(Some(screen()), &Keymap::default());
        // A send archives under the data dir: this test's own, never the developer's.
        app.data_dir = std::env::temp_dir().join(format!("plannotator-tui-no-reply-{}", std::process::id()));
        app.add_block_annotation(0, plannotator_tui_schema::Kind::Comment, "x".to_owned()).expect("note");
        press(&mut app, 's');
        assert_eq!(app.open.source.name, "pi · no reply yet", "the note is not dropped");
        assert_eq!(app.status.as_deref(), Some("send or remove the notes on this page first"));
        app.send_feedback().expect("send");
        press(&mut app, 's');
        assert_eq!(app.open.source, screen(), "a sent note is in the agent's hands");
        let _ = std::fs::remove_dir_all(&app.data_dir);
    }

    #[test]
    fn a_rebound_key_is_the_one_the_page_and_the_hints_name() {
        let keys: Keymap = toml::from_str("show-screen = [\"O\"]\n").expect("keys");
        let mut app = page(Some(screen()), &keys);
        assert!(app.open.source.content.contains("Press `O` to see"), "{}", app.open.source.content);
        let rows = draw(&mut app);
        assert!(rows.iter().any(|row| row.contains("O pane output")), "{rows:?}");
        press(&mut app, 's');
        assert_eq!(app.open.source.name, "pi · no reply yet");
        press(&mut app, 'O');
        assert_eq!(app.open.source.name, "pi · screen");
    }
}
