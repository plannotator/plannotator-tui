//! The code review draws on the terminal's own background, as the document screen does: only
//! changed lines and hunk headings carry a colour of their own. The whole-file view's engine
//! does the same, and so does a light terminal's palette.

use std::time::Duration;

use diffs_rs::theme::Appearance;

use plannotator_tui_review::Request;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::Color;

use super::whole_flow::settle_whole;
use super::*;
use crate::config::review::{DiffTheme, ReviewConfig};
use crate::review::diff::{Diff, Progress};
use crate::review::settings::{ROWS, Row};

fn buffer(screen: &mut Screen) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(160, 40)).expect("terminal");
    let mut drawn = Ok(());
    terminal.draw(|f| drawn = screen.draw(f)).expect("draw");
    drawn.expect("viewer draw");
    screen.after_draw();
    terminal.backend().buffer().clone()
}

/// Every cell's symbol, foreground and background, row by row.
fn cells(buffer: &Buffer) -> Vec<Vec<(String, Color, Color)>> {
    let width = buffer.area.width;
    (0..buffer.area.height)
        .map(|y| {
            (0..width)
                .filter_map(|x| buffer.cell((x, y)).map(|c| (c.symbol().to_owned(), c.fg, c.bg)))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn row(buffer: &Buffer, text: &str) -> Vec<(String, Color, Color)> {
    let width = buffer.area.width;
    (0..buffer.area.height)
        .map(|y| {
            (0..width)
                .filter_map(|x| buffer.cell((x, y)).map(|c| (c.symbol().to_owned(), c.fg, c.bg)))
                .collect::<Vec<_>>()
        })
        .find(|cells| cells.iter().map(|(s, _, _)| s.as_str()).collect::<String>().contains(text))
        .unwrap_or_else(|| panic!("no row with {text:?}"))
}

#[test]
fn the_diff_leaves_context_and_empty_rows_to_the_terminal_background() {
    let fixture = Fixture::new("look");
    // Two files, so the viewer shows its file list.
    fixture.write("notes.txt", "changed\n");
    let mut screen = fixture.open();
    let buffer = buffer(&mut screen);
    // A plain context line and the file list: no background, and plain text in the
    // terminal's own colour.
    let context = row(&buffer, "def add(a, b):");
    assert!(context.iter().all(|(_, _, bg)| *bg == Color::Reset), "{context:?}");
    assert!(context.iter().any(|(s, fg, _)| s != " " && *fg == Color::Reset), "{context:?}");
    let files = row(&buffer, "Files");
    assert!(files.iter().all(|(_, _, bg)| *bg == Color::Reset), "{files:?}");
    // A changed line keeps its tint.
    let added = row(&buffer, "total = a + b");
    assert!(added.iter().any(|(_, _, bg)| matches!(bg, Color::Rgb(..))), "{added:?}");
}

#[test]
fn the_whole_file_view_leaves_its_lines_and_empty_rows_to_the_terminal_background_too() {
    let fixture = Fixture::new("look-whole");
    let mut screen = fixture.open();
    at(&mut screen, 9);
    keys(&mut screen, "o");
    settle_whole(&mut screen);
    let buffer = buffer(&mut screen);
    let rows = cells(&buffer);
    let text =
        |cells: &[(String, Color, Color)]| cells.iter().map(|(s, _, _)| s.as_str()).collect::<String>();
    assert!(text(&rows[0]).starts_with(" Whole file · new · app.py "), "{:?}", text(&rows[0]));
    // Below the header and the file's heading, everything the view draws: the file's lines,
    // changed or not, and the rows under its last line.
    let last = row(&buffer, "print(add(1, 2))");
    assert!(last.iter().all(|(_, _, bg)| *bg == Color::Reset), "{last:?}");
    assert!(last.iter().any(|(s, fg, _)| s != " " && *fg == Color::Reset), "{last:?}");
    let footer = rows.len() - 3;
    let below = rows.iter().position(|r| text(r).contains("print(add(1, 2))")).expect("last line") + 1;
    assert!(below < footer, "the file is shorter than the screen");
    for (y, cells) in rows.iter().enumerate().take(footer).skip(below) {
        assert!(cells.iter().all(|(_, _, bg)| *bg == Color::Reset), "row {y}: {cells:?}");
    }
}

/// The fixture's diff drawn by a viewer of its own with `settings`, light or dark, at 160×40,
/// and what its footer would say.
fn viewer(fixture: &Fixture, light: bool, settings: &ReviewConfig) -> (Buffer, Option<String>) {
    let (_repo, capture) =
        crate::review::capture(&fixture.repo(), &Request::Uncommitted { base: None }).expect("capture");
    let (wake, _ready) = std::sync::mpsc::sync_channel(1);
    let paths: Vec<String> = capture.files.iter().map(|f| f.path.clone()).collect();
    let mut diff = Diff::open(&capture, &paths, settings, light, wake).expect("viewer");
    let mut terminal = Terminal::new(TestBackend::new(160, 40)).expect("terminal");
    let started = Instant::now();
    loop {
        diff.poll(&capture).expect("poll");
        let mut drawn = Ok(());
        terminal.draw(|f| drawn = diff.draw(f, f.area())).expect("draw");
        drawn.expect("viewer draw");
        diff.after_draw();
        if diff.files_shown() == capture.files.len() && diff.progress() == Progress::Ready {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "the viewer never loaded");
        std::thread::sleep(Duration::from_millis(10));
    }
    let buffer = terminal.backend().buffer().clone();
    let notice = diff.take_notice();
    let _ = diff.close();
    (buffer, notice)
}

/// How light a colour is, 0 to 255; `None` for one the terminal picks.
fn lightness(color: Color) -> Option<u32> {
    match color {
        Color::Rgb(r, g, b) => Some((u32::from(r) + u32::from(g) + u32::from(b)) / 3),
        _ => None,
    }
}

#[test]
fn a_light_terminal_keeps_its_own_background_with_light_tints_on_changed_lines() {
    let fixture = Fixture::new("look-light");
    fixture.write("notes.txt", "changed\n");
    for light in [true, false] {
        let (buffer, _) = viewer(&fixture, light, &ReviewConfig::DEFAULT);
        let context = row(&buffer, "def add(a, b):");
        assert!(context.iter().all(|(_, _, bg)| *bg == Color::Reset), "light {light}: {context:?}");
        let added = row(&buffer, "total = a + b");
        let tint = added.iter().find_map(|(_, _, bg)| lightness(*bg)).expect("a tint on the added line");
        if light {
            assert!(tint > 160, "a light tint on a light terminal: {added:?}");
        } else {
            assert!(tint < 96, "a dark tint on a dark terminal: {added:?}");
        }
        // The text on the tint is readable against it: dark on light, light on dark.
        let ink = added.iter().filter(|(s, _, _)| s.trim() != "").find_map(|(_, fg, _)| lightness(*fg));
        if let Some(ink) = ink {
            assert!(if light { ink < tint } else { ink > tint }, "light {light}: {added:?}");
        }
    }
}

/// A theme file the way VS Code and Shiki write them: no Git colours, the gutter ones stand in.
const THEME: &str = r##"{
  "colors": {
    "editor.background": "#101020",
    "editor.foreground": "#e0e0e0",
    "editorGutter.addedBackground": "#00ff00",
    "editorGutter.deletedBackground": "#ff0000",
    "terminal.ansiBlue": "#0000ff"
  },
  "tokenColors": [{ "scope": ["keyword", "storage"], "settings": { "foreground": "#ab12cd" } }]
}"##;

/// The test theme's keyword colour.
const KEYWORD: Color = Color::Rgb(0xab, 0x12, 0xcd);

/// Settings that name a theme file holding `json`, written beside the fixture's repository.
fn with_theme_file(fixture: &Fixture, json: &str) -> ReviewConfig {
    let file = fixture.dir.join("theme.json");
    std::fs::write(&file, json).expect("theme");
    ReviewConfig { theme_file: Some(file.display().to_string()), ..ReviewConfig::DEFAULT }
}

/// The background of the fixture's added line.
fn tint(buffer: &Buffer) -> Option<Color> {
    row(buffer, "total = a + b").iter().find_map(|(_, _, bg)| lightness(*bg).map(|_| *bg))
}

#[test]
fn a_theme_file_colours_the_diff() {
    let fixture = Fixture::new("look-theme-file");
    let settings = with_theme_file(&fixture, THEME);
    let (own, _) = viewer(&fixture, false, &ReviewConfig::DEFAULT);
    let (themed, notice) = viewer(&fixture, false, &settings);
    assert_eq!(notice, None);
    let context = row(&themed, "def add(a, b):");
    assert!(context.iter().any(|(_, fg, _)| *fg == KEYWORD), "the theme's keyword colour: {context:?}");
    assert_ne!(tint(&themed), tint(&own), "the added line is tinted from the theme's green");
}

#[test]
fn a_theme_file_the_diff_cannot_use_leaves_its_own_colours() {
    let fixture = Fixture::new("look-theme-file-broken");
    let settings = with_theme_file(&fixture, "{}");
    let (own, _) = viewer(&fixture, false, &ReviewConfig::DEFAULT);
    let (fallback, notice) = viewer(&fixture, false, &settings);
    assert!(notice.as_deref().is_some_and(|n| n.contains("theme_file")), "{notice:?}");
    assert!(!row(&fallback, "def add(a, b):").iter().any(|(_, fg, _)| *fg == KEYWORD));
    assert_eq!(tint(&fallback), tint(&own));
}

#[test]
fn a_theme_file_the_diff_cannot_use_is_named_with_why_as_the_review_opens() {
    let fixture = Fixture::new("look-theme-file-notice");
    fixture.write("notes.txt", "changed\n");
    let theme = fixture.dir.join("theme.json");
    std::fs::write(&theme, "{}").expect("theme");
    fixture.write_config(&format!("[review]\ntheme_file = '{}'\n", theme.display()));
    let screen = fixture.open_configured();
    let status = screen.status.as_deref().unwrap_or_default();
    // Why first, then the file: a narrow footer cuts the end of a long path, not the reason.
    let why = status.starts_with("theme_file not used: ") && status.contains("missing field `colors`");
    assert!(why && status.contains(&format!("({})", theme.display())), "{status:?}");
    let colors = screen.setting_value(Row::Theme);
    assert!(!colors.contains("theme.json"), "the menu does not name a file it can't use: {colors:?}");
}

#[test]
fn the_colors_row_names_a_typed_theme_file_and_leaves_theme_as_it_is() {
    let fixture = Fixture::new("look-theme-file-menu");
    fixture.write("notes.txt", "changed\n");
    let theme = fixture.dir.join("dusk.json");
    std::fs::write(&theme, THEME.replacen('{', "{\n  \"type\": \"dark\",", 1)).expect("theme");
    fixture.write_config(&format!("[review]\ntheme_file = '{}'\ntheme = \"light\"\n", theme.display()));
    let mut screen = fixture.open_configured();
    assert_eq!(screen.setting_value(Row::Theme), "dusk.json \u{b7} dark");
    buffer(&mut screen);
    let at = ROWS.iter().position(|row| *row == Row::Theme).expect("the Colors row");
    keys(&mut screen, &format!(",{}", "j".repeat(at)));
    assert_eq!(screen.mode, crate::review::Mode::Settings(at));
    press(&mut screen, KeyCode::Right);
    buffer(&mut screen);
    assert_eq!(screen.settings.now.theme, DiffTheme::Light, "theme as the config file says");
    assert_eq!(screen.diff.options().appearance, Appearance::Dark, "the file's type");
    assert!(!fixture.state().exists(), "nothing new to remember");
    let status = screen.status.as_deref().unwrap_or_default();
    assert!(status.contains("dusk.json") && status.contains("type says"), "{status:?}");
}

#[test]
fn a_theme_files_type_picks_dark_or_light_and_theme_does_for_a_file_without_one() {
    let fixture = Fixture::new("look-theme-file-type");
    let untyped = with_theme_file(&fixture, THEME);
    let settings = with_theme_file(&fixture, &THEME.replacen('{', "{\n  \"type\": \"light\",", 1));
    let (_repo, capture) =
        crate::review::capture(&fixture.repo(), &Request::Uncommitted { base: None }).expect("capture");
    let paths: Vec<String> = capture.files.iter().map(|f| f.path.clone()).collect();
    let drawn = |settings: &ReviewConfig| {
        let (wake, _ready) = std::sync::mpsc::sync_channel(1);
        let mut diff = Diff::open(&capture, &paths, settings, false, wake).expect("viewer");
        let appearance = diff.options().appearance;
        let _ = diff.close();
        appearance
    };
    assert_eq!(drawn(&settings), Appearance::Light, "the file's type over the dark app");
    let dark = ReviewConfig { theme: DiffTheme::Dark, ..settings.clone() };
    assert_eq!(drawn(&dark), Appearance::Light, "the file's type over theme = dark");
    let light = ReviewConfig { theme: DiffTheme::Light, ..untyped };
    assert_eq!(drawn(&light), Appearance::Light, "theme for a file without a type");
}
