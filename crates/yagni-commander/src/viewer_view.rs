//! The F3 viewer: a read-only window on one file. All byte work is in
//! `yagni_commander_core::viewer`; this draws the rows around the top byte
//! position, handles keys and the mouse, and shows the line count once the
//! background scan finishes.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::component::ActiveTheme;
use gpui_kit::{
    App, AppContext, Context, FocusHandle, Global, HighlightStyle, SharedString, StyledText,
    Subscription, Window, WindowBounds, WindowOptions, div, font, prelude::*, px,
};
use yagni_commander_core::archive::IN_ARCHIVE;
use yagni_commander_core::find::text::Text;
use yagni_commander_core::format_size;
use yagni_commander_core::launch;
use yagni_commander_core::viewer::{
    Album, Direction, Document, Encoding, FileSource, FileStamp, Flip, Highlight, LineIndex, Row,
    Visible, Wrap, is_picture_name,
};
use yagni_commander_core::watch::PanelWatcher;

use crate::actions::VIEWER_CONTEXT;
use crate::actions::viewer::{
    Close, Copy as CopySelection, Edit, End, Find, FindNext, FindPrevious, Help, LineDown, LineUp,
    PageDown, PageUp, PickLanguage, Reload, ScrollLeft, ScrollRight, SelectAll, ShowHex, ShowImage,
    ShowMarkdown, ShowSource, ShowText, Start, ToggleAscii, ToggleWrap, ZoomIn, ZoomOut, ZoomReset,
};
use crate::app_state::AppState;
use crate::file_manager::commands::{configured_editor, show_error, show_message};
use crate::rem_scope::RemScope;
use crate::scroll_area::{min_thumb, thin_thumb};
use crate::theme::Theme;
use crate::title_bar;
use crate::zoom::{Zoom, rems_from_px, scaled};

mod help;
mod language;
mod markdown;
mod picture;
mod reload;
mod search;
mod select;
mod source;

use markdown::{Markdown, Scroll};
use picture::PictureMode;
use select::{Run, Selection};

const PADDING: f32 = 8.0;
/// Markdown mode's side margins (reflowed text needs more air).
const MARKDOWN_PADDING: f32 = 32.0;
const LINE_HEIGHT: f32 = 18.0;
const STATUS_HEIGHT: f32 = 22.0;
/// The text size (gpui-component's default monospace size).
const MONO_SIZE: f32 = 13.0;
/// The status line's text size.
const STATUS_TEXT: f32 = 12.0;
/// Columns per Left/Right.
const H_STEP: u32 = 8;
/// Before the first layout.
const FALLBACK_ROWS: usize = 20;

/// The window title: the file's full path, as the panel shows it (inside an
/// archive or on a host, not the private copy's), alone (owner, 2026-11-20).
pub fn window_title(shown: &Path) -> String {
    shown.display().to_string()
}

/// Opens `path` in a new viewer window, placed where the last viewer was or
/// over the main window (`main`).
/// `shown`: the path for the title, `path` unless that is a private copy.
/// `temp`: the private copy of an archive entry that `path` is in, deleted
/// with the window.
/// `search`: Alt-F7's text, searched for from the start of the file.
/// `album`: the pictures image mode flips through, at `path`.
/// A Markdown file or an image (by the extension) opens in that mode, unless
/// it is opened for a search, whose match is in the file's text; a file with
/// a grammar opens in source mode (also for a search: its rows are the
/// text's).
/// gpui opens the window after this returns: an error from here is the
/// file's, and a window that fails to open shows a box of its own.
pub fn open(
    path: PathBuf,
    shown: &Path,
    main: WindowBounds,
    temp: Option<tempfile::TempDir>,
    search: Option<Text>,
    album: Option<Album>,
    cx: &mut App,
) -> io::Result<()> {
    let source = FileSource::open(&path)?;
    let bounds = cx.global::<AppState>().viewer_bounds(main, cx);
    let options = WindowOptions {
        window_bounds: Some(bounds),
        app_id: Some(crate::windows::APP_ID.into()),
        ..title_bar::window_options()
    };
    let title = window_title(shown);
    let opening = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| {
            let markdown = search.is_none() && markdown::is_markdown_name(&path);
            let picture = search.is_none() && is_picture_name(&path);
            let mut view = ViewerView::new(path, source, temp, window, cx);
            view.album = album;
            view.set_title(title, window);
            // Over the limits a mode isn't taken, quietly: nobody asked.
            if picture {
                view.show_picture(window, cx);
            } else if !(markdown && view.try_markdown(cx).is_ok()) {
                view.open_source(window, cx);
            }
            if let Some(text) = search {
                view.search_from_start(text, window, cx);
            }
            view
        })
    });
    let asked_from = cx.active_window();
    cx.spawn(async move |cx| match opening.await {
        Ok((window, _)) => cx.update(|cx| crate::windows::maximize_late(window, bounds, cx)),
        Err(e) => {
            log::error!("cannot open a viewer window: {e:#}");
            if let Some(from) = asked_from {
                let _ = from.update(cx, |_, window, cx| {
                    let back = window.focused(cx);
                    show_error("Cannot view file", e.to_string(), back, window, cx);
                });
            }
        }
    })
    .detach();
    Ok(())
}

/// The wrap mode the last `W` chose, which every viewer opens in: off at
/// start, for the session only (owner, 2026-11-06).
#[derive(Default, Clone, Copy)]
pub struct Wrapping(pub bool);

impl Global for Wrapping {}

pub struct ViewerView {
    path: PathBuf,
    /// The window's title, for our own title bar.
    title: SharedString,
    doc: Document<FileSource>,
    focus: FocusHandle,
    wrap: bool,
    /// Hex mode (`H`); `wrap` is kept for the way back.
    hex: bool,
    /// Text mode shows ASCII only (`A`); on from the start for a binary
    /// file. Source mode, whose files are UTF-8, shows everything.
    ascii: bool,
    /// Markdown mode (`M`), over the text or hex mode kept below it.
    markdown: Option<Markdown>,
    /// Source mode (`S`): the text mode, with syntax colors.
    source: Option<source::SourceMode>,
    /// Image mode (`I`), over whatever mode is kept below it.
    picture: Option<PictureMode>,
    /// The pictures PageUp, PageDown, Home and End flip through in image
    /// mode. `None` for a private copy and from the find dialog.
    album: Option<Album>,
    /// The language popup (`L`), while open.
    language: Option<language::Open>,
    /// The last image read started, so a stale poll stops.
    next_picture: u64,
    /// Byte position of the top row (always a row start).
    top: u64,
    /// Columns per row in wrap mode, from the last layout.
    cols: u32,
    screen_rows: usize,
    /// No-wrap mode: first column shown.
    h_offset: u32,
    /// Widest row on screen, for clamping `h_offset`.
    widest: u32,
    lines: Option<Arc<LineIndex>>,
    /// Line of `top`, cached while `top` doesn't change.
    top_line: Option<(u64, u64)>,
    cancel_count: Arc<AtomicBool>,
    /// Ctrl-F / F3 / Shift-F3.
    search: search::SearchState,
    /// Tests: what the rows last drawn showed.
    #[cfg(test)]
    shown: Shown,
    /// The key overlay (`?`) shows.
    help: bool,
    /// The mouse selection (a byte range), and whether a drag is extending
    /// it.
    selection: Option<Selection>,
    selecting: bool,
    /// Auto-scroll is ticking (a drag past an edge).
    autoscrolling: bool,
    /// Where the mouse was last, for auto-scroll.
    last_mouse: gpui_kit::Point<gpui_kit::Pixels>,
    /// Width of a column in pixels, from the last layout.
    char_width: f32,
    /// The rows last drawn, for hit tests.
    drawn: Vec<Row>,
    /// Bytes shown, for the scrollbar thumb and the percentage.
    shown_end: u64,
    dragging_thumb: bool,
    /// Fractional rows of wheel scrolling not applied yet.
    wheel_rows: f32,
    /// Fractional columns of sideways wheel scrolling not applied yet.
    wheel_cols: f32,
    _subscriptions: Vec<Subscription>,
    /// The version of the file on screen.
    stamp: FileStamp,
    /// The file on disk is another version than `stamp`.
    changed: bool,
    /// Watches the file's folder, while the window lives. `None` for a
    /// private copy, or when the folder can't be watched.
    _watcher: Option<PanelWatcher>,
    /// The private copy of an archive entry, deleted with the window.
    temp: Option<tempfile::TempDir>,
}

impl ViewerView {
    fn new(
        path: PathBuf,
        source: FileSource,
        temp: Option<tempfile::TempDir>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let subscriptions = vec![cx.observe_window_bounds(window, |_, window, cx| {
            AppState::remember_viewer(window.window_bounds(), cx);
        })];
        AppState::remember_viewer(window.window_bounds(), cx);

        let cancel_count = reload::start_count(&source, cx);
        let watcher = temp
            .is_none()
            .then(|| reload::watch_file(&path, cx))
            .flatten();

        let stamp = source.stamp();
        let mut doc = Document::new(source);
        let ascii = doc.is_binary();
        let mut view = Self {
            path,
            title: SharedString::default(),
            stamp,
            changed: false,
            _watcher: watcher,
            doc,
            focus,
            wrap: cx.try_global::<Wrapping>().is_some_and(|w| w.0),
            hex: false,
            ascii,
            markdown: None,
            source: None,
            picture: None,
            album: None,
            language: None,
            next_picture: 0,
            top: 0,
            cols: 80,
            screen_rows: FALLBACK_ROWS,
            h_offset: 0,
            widest: 0,
            lines: None,
            top_line: None,
            cancel_count,
            search: search::SearchState::default(),
            #[cfg(test)]
            shown: Shown::default(),
            help: false,
            selection: None,
            selecting: false,
            autoscrolling: false,
            last_mouse: Default::default(),
            char_width: 8.0,
            drawn: Vec::new(),
            shown_end: 0,
            dragging_thumb: false,
            wheel_rows: 0.0,
            wheel_cols: 0.0,
            _subscriptions: subscriptions,
            temp,
        };
        view.sync_encoding();
        view
    }

    fn layout(&self) -> Wrap {
        if self.hex {
            Wrap::Hex
        } else if self.wrap {
            Wrap::Columns(self.cols)
        } else {
            Wrap::Off
        }
    }

    fn set_top(&mut self, top: u64, cx: &mut Context<Self>) {
        self.top = top;
        cx.notify();
    }

    fn down(&mut self, by: usize, cx: &mut Context<Self>) {
        let top = self
            .doc
            .scroll_down(self.top, by, self.screen_rows, self.layout());
        self.set_top(top, cx);
    }

    fn up(&mut self, by: usize, cx: &mut Context<Self>) {
        let top = self.doc.scroll_up(self.top, by, self.layout());
        self.set_top(top, cx);
    }

    fn page(&self) -> usize {
        self.screen_rows.saturating_sub(1).max(1)
    }

    fn end(&mut self, cx: &mut Context<Self>) {
        let top = self.doc.last_top(self.screen_rows, self.layout());
        self.set_top(top, cx);
    }

    /// Whether rows are cut to the window (wrap mode) rather than scrolled
    /// sideways (no wrap, hex).
    fn wraps_rows(&self) -> bool {
        self.layout() == Wrap::Columns(self.cols)
    }

    fn toggle_wrap(&mut self, cx: &mut Context<Self>) {
        if self.hex || self.markdown.is_some() || self.picture.is_some() {
            return;
        }
        self.wrap = !self.wrap;
        cx.set_global(Wrapping(self.wrap));
        self.relayout(cx);
    }

    /// `A`: ASCII only or UTF-8, in text mode.
    fn toggle_ascii(&mut self, cx: &mut Context<Self>) {
        if self.hex || self.markdown.is_some() || self.picture.is_some() || self.source.is_some() {
            return;
        }
        self.ascii = !self.ascii;
        self.sync_encoding();
        cx.notify();
    }

    /// Reads the rows as the mode says, after a change of `ascii`, `source`
    /// or the file. Rows can start elsewhere then: the one holding the top
    /// byte goes on top.
    pub(super) fn sync_encoding(&mut self) {
        let encoding = if self.ascii && self.source.is_none() {
            Encoding::Ascii
        } else {
            Encoding::Utf8
        };
        if self.doc.encoding() != encoding {
            self.doc.set_encoding(encoding);
            self.top = self.doc.row_start_at(self.top, self.layout());
        }
    }

    /// `M`: Markdown mode, over the text or hex mode, which stays below it,
    /// at the place the text showed. A file too large or with a paragraph
    /// too long stays in its mode, with a box saying why.
    fn show_markdown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let entering = self.markdown.is_none();
        match self.try_markdown(cx) {
            Ok(()) => {
                if entering && let Some(markdown) = &self.markdown {
                    markdown.go_to_byte(self.top as usize, cx);
                }
                self.leave_picture(window, cx);
            }
            Err(message) => {
                let back = Some(self.focus.clone());
                show_message("Markdown", message, "OK", back, window, cx);
            }
        }
    }

    /// Markdown mode, or why the file can't be shown so.
    fn try_markdown(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if self.markdown.is_some() {
            return Ok(());
        }
        let len = self.doc.len();
        let mut bytes = Vec::new();
        let refused = markdown::too_large(len).or_else(|| {
            bytes = self.doc.bytes(0, len as usize);
            markdown::too_long(&bytes)
        });
        if let Some(message) = refused {
            return Err(message);
        }
        let dir = self.path.parent().unwrap_or(Path::new("/"));
        self.markdown = Some(Markdown::new(&bytes, dir, cx));
        cx.notify();
        Ok(())
    }

    /// Out of Markdown mode, if in it, with the text's top row at the place
    /// it showed.
    pub(super) fn leave_markdown(&mut self, cx: &mut Context<Self>) {
        let Some(markdown) = self.markdown.take() else {
            return;
        };
        if let Some(at) = markdown.top_byte(cx) {
            let layout = self.layout();
            let top = self
                .doc
                .row_start_at((at as u64).min(self.doc.len()), layout);
            let last = self.doc.last_top(self.screen_rows, layout);
            self.set_top(top.min(last), cx);
        }
    }

    /// `T` (`hex` false) and `H` (true): the text or hex view, also out of
    /// Markdown or image mode, at the place Markdown mode showed. Text comes
    /// back in the wrap mode it had.
    fn show_bytes(&mut self, hex: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_picture(window, cx);
        self.leave_markdown(cx);
        self.source = None;
        self.sync_encoding();
        if self.hex != hex {
            self.hex = hex;
            self.relayout(cx);
        }
        cx.notify();
    }

    /// The moving keys. In image mode Up and Down move a zoomed picture and
    /// the others flip to another one, zoomed or not (owner, 2026-12-12: a
    /// key does the same at every zoom).
    fn move_view(&mut self, scroll: Scroll, window: &mut Window, cx: &mut Context<Self>) {
        if self.picture.is_none() {
            self.scroll(scroll, cx);
            return;
        }
        match scroll {
            Scroll::Lines(n) => self.scroll_picture(n > 0.0, window, cx),
            Scroll::Pages(n) if n > 0.0 => self.flip(Flip::Next, window, cx),
            Scroll::Pages(_) => self.flip(Flip::Previous, window, cx),
            Scroll::Start => self.flip(Flip::First, window, cx),
            Scroll::End => self.flip(Flip::Last, window, cx),
        }
    }

    /// Left/Right: a zoomed picture, else the columns.
    fn move_sideways(&mut self, right: bool, window: &Window, cx: &mut Context<Self>) {
        if self.picture.is_some() {
            self.scroll_picture_h(right, window, cx);
        } else {
            self.scroll_h(right, cx);
        }
    }

    /// The zoom keys (`None`: Ctrl-0): the picture's own zoom in image
    /// mode, else the viewer's text level.
    fn zoom(&mut self, zoom_in: Option<bool>, window: &mut Window, cx: &mut Context<Self>) {
        match (self.picture.is_some(), zoom_in) {
            (true, Some(zoom_in)) => self.zoom_picture(zoom_in, window, cx),
            (true, None) => self.fit_picture(window, cx),
            (false, Some(zoom_in)) => {
                crate::zoom::change_viewer(if zoom_in { 1.0 } else { -1.0 }, cx)
            }
            (false, None) => crate::zoom::reset_viewer(cx),
        }
    }

    /// The keys that move the view, in either mode.
    fn scroll(&mut self, scroll: Scroll, cx: &mut Context<Self>) {
        if self.picture.is_some() {
            return;
        }
        if let Some(markdown) = &self.markdown {
            markdown.scroll(scroll, cx);
            cx.notify();
            return;
        }
        match scroll {
            Scroll::Lines(n) if n < 0.0 => self.up(1, cx),
            Scroll::Lines(_) => self.down(1, cx),
            Scroll::Pages(n) => {
                let page = self.page();
                if n < 0.0 {
                    self.up(page, cx)
                } else {
                    self.down(page, cx)
                }
            }
            Scroll::Start => self.set_top(0, cx),
            Scroll::End => self.end(cx),
        }
    }

    /// After a mode change: the row holding the top byte goes on top.
    fn relayout(&mut self, cx: &mut Context<Self>) {
        self.h_offset = 0;
        let top = self.doc.row_start_at(self.top, self.layout());
        self.set_top(top, cx);
    }

    fn scroll_h(&mut self, right: bool, cx: &mut Context<Self>) {
        self.scroll_cols(
            if right {
                H_STEP as i64
            } else {
                -(H_STEP as i64)
            },
            cx,
        );
    }

    /// Sideways by `cols` columns (negative: left), never past the widest
    /// row on screen. Only when rows scroll sideways.
    fn scroll_cols(&mut self, cols: i64, cx: &mut Context<Self>) {
        if self.wraps_rows() || self.markdown.is_some() || self.picture.is_some() || cols == 0 {
            return;
        }
        let max = self.widest.saturating_sub(self.cols);
        let to = (i64::from(self.h_offset) + cols).max(0);
        // Right never goes past the widest row, but never jumps back either.
        self.h_offset = to.min(i64::from(max.max(self.h_offset))) as u32;
        cx.notify();
    }

    /// Escape: closes the key overlay, else stops a running search, else
    /// closes the window.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.help {
            self.toggle_help(cx);
        } else if !self.stop_search(cx) {
            window.remove_window();
        }
    }

    /// F4: opens the file in the configured editor; the viewer stays open.
    /// An archive entry is a private copy deleted with the window, so it is
    /// refused, as F4 is inside an archive in the panels.
    fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let refocus = Some(self.focus.clone());
        if self.temp.is_some() {
            show_error("Inside an archive", IN_ARCHIVE, refocus, window, cx);
            return;
        }
        let Some(editor) = configured_editor(refocus.clone(), window, cx) else {
            return;
        };
        if let Err(e) = launch::open_in_editor(&editor, &self.path) {
            show_error("Cannot open editor", e.to_string(), refocus, window, cx);
        }
    }

    /// Rows and columns that fit the window, and a column's width, from the
    /// monospace font.
    fn measure(&self, window: &mut Window, cx: &App) -> (usize, u32, f32) {
        let theme = cx.theme();
        let font = font(theme.mono_font_family.clone());
        let text_system = window.text_system();
        let char_width = text_system
            .advance(
                text_system.resolve_font(&font),
                px(at_level(MONO_SIZE, cx)),
                'M',
            )
            .map(|s| f32::from(s.width))
            .unwrap_or(8.0)
            .max(1.0);
        let viewport = window.viewport_size();
        let padding = padding(window, cx);
        let width = f32::from(viewport.width) - 2.0 * padding - scrollbar_width(cx);
        let height = f32::from(viewport.height)
            - title_bar::height(window, cx)
            - 2.0 * padding
            - status_height(window, cx);
        let rows = (height / line_height(window, cx)).floor().max(1.0) as usize;
        let cols = (width / char_width).floor().max(1.0) as u32;
        (rows, cols, char_width)
    }

    fn set_title(&mut self, title: String, window: &mut Window) {
        window.set_window_title(&title);
        self.title = title.into();
    }

    /// Up to `n` rows from the top, with the search match and the selection.
    fn layout_rows(&mut self, n: usize) -> Vec<Row> {
        let selection = self.selection.as_ref().map(Selection::range);
        let hl = Highlight {
            mark: self.search.current.as_ref(),
            selection: selection.as_ref(),
        };
        self.doc.marked_rows(self.top, n, self.layout(), hl)
    }

    /// "file.txt · 1.2 MiB · 37% · wrap · UTF-8 · line 120 of 5,000" (or
    /// ASCII), or in image
    /// mode "b.png · 2 / 14 · 1.2 MiB · image · 800x600 · PNG". Source mode's
    /// language is drawn apart, at the right (`language_button`).
    pub(crate) fn status_text(&mut self, cx: &App) -> String {
        let name = self
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let len = self.doc.len();
        let percent = (self.shown_end * 100)
            .checked_div(len)
            .unwrap_or(100)
            .min(100);
        if let Some(picture) = &self.picture {
            let place = self.album.as_ref().and_then(Album::place);
            let place = place.map_or_else(String::new, |(at, of)| format!(" · {at} / {of}"));
            return format!(
                "{name}{place} · {} · {}",
                format_size(len),
                picture.status()
            );
        }
        if let Some(searching) = self.searching_text() {
            return format!("{name} · {} · {searching}", format_size(len));
        }
        if let Some(markdown) = &self.markdown {
            let percent = markdown.percent(cx);
            return format!("{name} · {} · markdown · {percent}%", format_size(len));
        }
        if self.hex {
            return format!(
                "{name} · {} · {percent}% · hex · offset {:X}",
                format_size(len),
                self.top
            );
        }
        let wrap = if self.wrap { "wrap" } else { "no wrap" };
        let encoding = match self.doc.encoding() {
            Encoding::Ascii => "ASCII",
            Encoding::Utf8 => "UTF-8",
        };
        let line = match &self.lines {
            None => "counting lines...".to_owned(),
            Some(index) => {
                let top_line = match self.top_line {
                    Some((top, line)) if top == self.top => line,
                    _ => {
                        let line = index.line_of(&mut self.doc, self.top);
                        self.top_line = Some((self.top, line));
                        line
                    }
                };
                if index.lines() == 0 {
                    "0 lines".to_owned()
                } else {
                    format!("line {top_line} of {}", index.lines())
                }
            }
        };
        format!(
            "{name} · {} · {percent}% · {wrap} · {encoding} · {line}",
            format_size(len)
        )
    }

    #[cfg(test)]
    pub(crate) fn path(&self) -> &std::path::Path {
        &self.path
    }
    #[cfg(test)]
    pub(crate) fn top(&self) -> u64 {
        self.top
    }
    #[cfg(test)]
    pub(crate) fn wraps(&self) -> bool {
        self.wrap
    }
    #[cfg(test)]
    pub(crate) fn hex(&self) -> bool {
        self.hex
    }
    #[cfg(test)]
    fn markdown(&self) -> Option<&Markdown> {
        self.markdown.as_ref()
    }

    #[cfg(test)]
    fn source(&self) -> Option<&source::SourceMode> {
        self.source.as_ref()
    }

    #[cfg(test)]
    pub(crate) fn shown_colored(&self) -> &[Vec<(String, gpui_kit::Hsla)>] {
        &self.shown.colored
    }

    #[cfg(test)]
    fn picture(&self) -> Option<&PictureMode> {
        self.picture.as_ref()
    }

    /// How many picture reads have been started.
    #[cfg(test)]
    fn reads_started(&self) -> u64 {
        self.next_picture
    }

    #[cfg(test)]
    pub(crate) fn h_offset(&self) -> u32 {
        self.h_offset
    }
    #[cfg(test)]
    pub(crate) fn shown(&self) -> &[String] {
        &self.shown.rows
    }
    #[cfg(test)]
    pub(crate) fn screen_rows(&self) -> usize {
        self.screen_rows
    }

    #[cfg(test)]
    pub(crate) fn shown_selection(&self) -> &[Vec<String>] {
        &self.shown.selection
    }

    #[cfg(test)]
    pub(crate) fn selection_range(&self) -> Option<std::ops::Range<u64>> {
        self.selection
            .as_ref()
            .map(Selection::range)
            .filter(|r| !r.is_empty())
    }

    #[cfg(test)]
    pub(crate) fn char_width(&self) -> f32 {
        self.char_width
    }

    #[cfg(test)]
    pub(crate) fn shown_marks(&self) -> &[Vec<String>] {
        &self.shown.marks
    }

    #[cfg(test)]
    pub(crate) fn current_match(&self) -> Option<std::ops::Range<u64>> {
        self.search.current.clone()
    }

    #[cfg(test)]
    pub(crate) fn searching(&self) -> bool {
        self.search.running.is_some()
    }
}

/// Tests: the texts of the rows last drawn, and their marked and selected
/// parts.
#[cfg(test)]
#[derive(Default)]
struct Shown {
    rows: Vec<String>,
    marks: Vec<Vec<String>>,
    selection: Vec<Vec<String>>,
    /// Source mode's colored parts and their colors.
    colored: Vec<Vec<(String, gpui_kit::Hsla)>>,
}

#[cfg(test)]
impl Shown {
    fn push(
        &mut self,
        text: &str,
        marks: &[std::ops::Range<usize>],
        selection: &[std::ops::Range<usize>],
    ) {
        let parts =
            |rs: &[std::ops::Range<usize>]| rs.iter().map(|r| text[r.clone()].to_owned()).collect();
        self.rows.push(text.to_owned());
        self.marks.push(parts(marks));
        self.selection.push(parts(selection));
    }
}

impl Drop for ViewerView {
    fn drop(&mut self) {
        self.cancel_count.store(true, Ordering::Relaxed);
    }
}

impl ViewerView {
    /// Scrollbar track geometry in window coordinates: (top, height). The
    /// layout is fixed (padding, status line), so it follows from the window.
    fn track(window: &Window, cx: &App) -> (f32, f32) {
        let padding = padding(window, cx);
        let top = title_bar::height(window, cx) + padding;
        let height =
            f32::from(window.viewport_size().height) - top - padding - status_height(window, cx);
        (top, height.max(1.0))
    }

    /// Shows the row containing the byte at `fraction` of the file, but never
    /// past the last screen.
    fn jump_to(&mut self, fraction: f32, cx: &mut Context<Self>) {
        let len = self.doc.len();
        if len == 0 {
            return;
        }
        let pos = (len as f64 * f64::from(fraction.clamp(0.0, 1.0))) as u64;
        let wrap = self.layout();
        let top = self.doc.row_start_at(pos, wrap);
        let last = self.doc.last_top(self.screen_rows, wrap);
        self.set_top(top.min(last), cx);
    }

    fn drag_to(&mut self, y: f32, window: &Window, cx: &mut Context<Self>) {
        let (top, height) = Self::track(window, cx);
        self.jump_to((y - top) / height, cx);
    }

    fn on_wheel(&mut self, event: &gpui_kit::ScrollEvent, window: &Window, cx: &mut Context<Self>) {
        if self.picture.is_some() {
            // Moves a zoomed picture, both axes at once (no rows to keep).
            let delta = event.delta.pixel_delta(px(line_height(window, cx)));
            self.pan_picture((-f32::from(delta.x), -f32::from(delta.y)), window, cx);
            return;
        }
        if self.markdown.is_some() {
            // The view scrolled itself; the status line follows.
            cx.notify();
            return;
        }
        let line = line_height(window, cx);
        let delta = event.delta.pixel_delta(px(line));
        let (dx, dy) = (f32::from(delta.x), f32::from(delta.y));
        // One axis per event, the larger, like gpui's own scrolling: a
        // trackpad swipe is never quite straight.
        if dx.abs() > dy.abs() {
            if !self.wraps_rows() {
                // Positive x reveals what is to the left.
                self.wheel_cols -= dx / self.char_width;
                let whole = self.wheel_cols.trunc();
                self.wheel_cols -= whole;
                self.scroll_cols(whole as i64, cx);
            }
            return;
        }
        self.wheel_rows += dy / line;
        let whole = self.wheel_rows.trunc();
        self.wheel_rows -= whole;
        let rows = whole.abs() as usize;
        if whole < 0.0 {
            self.down(rows, cx);
        } else if whole > 0.0 {
            self.up(rows, cx);
        }
    }

    /// The scrollbar every list has, over byte positions.
    fn render_scrollbar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let len = self.doc.len().max(1) as f32;
        let shown = (self.shown_end - self.top) as f32 / len;
        // How far down, 1 at the end, so that a thumb drawn longer than its
        // share still ends with the track.
        let progress = (self.top as f32 / len / (1.0 - shown).max(f32::EPSILON)).min(1.0);
        let shortest = f32::from(min_thumb(cx)) / Self::track(window, cx).1;
        let size = shown.max(shortest).min(1.0);
        let all_shown = self.top == 0 && self.shown_end >= self.doc.len();
        div()
            .id("viewer-scrollbar")
            .debug_selector(|| "viewer-scrollbar".into())
            .w(px(scrollbar_width(cx)))
            .h_full()
            .flex_none()
            .relative()
            .on_mouse_down(
                gpui_kit::MouseButton::Left,
                cx.listener(|this, event: &gpui_kit::MouseDownEvent, window, cx| {
                    this.dragging_thumb = true;
                    this.drag_to(f32::from(event.position.y), window, cx);
                }),
            )
            .when(!all_shown, |track| {
                track.child(
                    thin_thumb(cx)
                        .debug_selector(|| "viewer-thumb".into())
                        .top(gpui_kit::relative(progress * (1.0 - size)))
                        .h(gpui_kit::relative(size)),
                )
            })
    }
}

impl Render for ViewerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (rows, cols, char_width) = self.measure(window, cx);
        self.screen_rows = rows;
        self.char_width = char_width;
        if cols != self.cols {
            self.cols = cols;
            if self.wraps_rows() {
                self.top = self.doc.row_start_at(self.top, self.layout());
            }
        }
        let mut visible = self.layout_rows(rows);
        let class_styles = self.color_rows(&mut visible, cx);
        self.shown_end = visible.last().map_or(self.top, |r| r.end);
        self.widest = visible.iter().map(|r| r.width).max().unwrap_or(0);

        let colors = Theme::get(cx).colors.clone();
        let dim = HighlightStyle {
            color: Some(colors.hidden.into()),
            ..Default::default()
        };
        let marked = HighlightStyle {
            color: Some(colors.text_on_accent.into()),
            background_color: Some(colors.accent.into()),
            ..Default::default()
        };
        let selected = HighlightStyle {
            color: Some(colors.text_on_selected.into()),
            background_color: Some(colors.selected.into()),
            ..Default::default()
        };
        #[cfg(test)]
        {
            self.shown = Shown::default();
        }
        let mut row_elements = Vec::with_capacity(visible.len());
        for (ix, row) in visible.iter().enumerate() {
            let Visible {
                text,
                dim: dims,
                marks,
                selection,
                classes,
            } = if self.wraps_rows() {
                Visible {
                    text: row.text.clone(),
                    dim: row.dim.clone(),
                    marks: row.marks.clone(),
                    selection: row.selection.clone(),
                    classes: row.classes.clone(),
                }
            } else {
                row.visible(self.h_offset, self.cols)
            };
            #[cfg(test)]
            {
                self.shown.push(&text, &marks, &selection);
                self.shown.colored.push(
                    classes
                        .iter()
                        .map(|(r, c)| {
                            let color = class_styles[*c as usize].color.unwrap_or_default();
                            (text[r.clone()].to_owned(), color)
                        })
                        .collect(),
                );
            }
            let highlights: Vec<_> = select::highlight_runs(&dims, &selection, &marks, &classes)
                .into_iter()
                .map(|(range, run)| {
                    let style = match run {
                        Run::Dim => dim,
                        Run::Selected => selected,
                        Run::Marked => marked,
                        Run::Class(class) => class_styles[class as usize],
                    };
                    (range, style)
                })
                .collect();
            let styled = StyledText::new(SharedString::from(text)).with_highlights(highlights);
            row_elements.push(
                div()
                    .debug_selector(move || format!("viewer-row-{ix}"))
                    .h(rems_from_px(LINE_HEIGHT))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .child(styled),
            );
        }
        self.drawn = visible;

        let status = self.status_text(cx);
        // Source mode's, in the text view (not over Markdown or a picture).
        let language = self
            .source_name()
            .filter(|_| self.picture.is_none() && self.markdown.is_none());
        let error = self.doc.error().map(str::to_owned);
        let mono = cx.theme().mono_font_family.clone();

        let viewer = div()
            .key_context(VIEWER_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Close, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &Edit, window, cx| this.edit(window, cx)))
            .on_action(cx.listener(|this, _: &Find, window, cx| this.open_find(window, cx)))
            .on_action(cx.listener(|this, _: &FindNext, window, cx| {
                this.find_again(Direction::Forward, window, cx)
            }))
            .on_action(cx.listener(|this, _: &FindPrevious, window, cx| {
                this.find_again(Direction::Backward, window, cx)
            }))
            .on_action(cx.listener(|this, _: &LineDown, window, cx| {
                this.move_view(Scroll::Lines(1.0), window, cx)
            }))
            .on_action(cx.listener(|this, _: &LineUp, window, cx| {
                this.move_view(Scroll::Lines(-1.0), window, cx)
            }))
            .on_action(cx.listener(|this, _: &PageDown, window, cx| {
                this.move_view(Scroll::Pages(1.0), window, cx)
            }))
            .on_action(cx.listener(|this, _: &PageUp, window, cx| {
                this.move_view(Scroll::Pages(-1.0), window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &Start, window, cx| {
                    this.move_view(Scroll::Start, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &End, window, cx| this.move_view(Scroll::End, window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleWrap, _, cx| this.toggle_wrap(cx)))
            .on_action(cx.listener(|this, _: &ToggleAscii, _, cx| this.toggle_ascii(cx)))
            .on_action(
                cx.listener(|this, _: &ShowText, window, cx| this.show_bytes(false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ShowHex, window, cx| this.show_bytes(true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowImage, window, cx| this.show_picture(window, cx)))
            .on_action(
                cx.listener(|this, _: &ShowMarkdown, window, cx| this.show_markdown(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowSource, window, cx| this.show_source(window, cx)))
            .on_action(
                cx.listener(|this, _: &PickLanguage, window, cx| this.toggle_language(window, cx)),
            )
            .on_action(cx.listener(|this, _: &Help, _, cx| this.toggle_help(cx)))
            .on_action(cx.listener(|this, _: &Reload, window, cx| this.reload(window, cx)))
            .on_action(cx.listener(|this, _: &SelectAll, _, cx| this.select_all(cx)))
            .on_action(cx.listener(|this, _: &CopySelection, window, cx| this.copy(window, cx)))
            .on_action(
                cx.listener(|this, _: &ScrollLeft, window, cx| {
                    this.move_sideways(false, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &ScrollRight, window, cx| {
                    this.move_sideways(true, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &ZoomIn, window, cx| this.zoom(Some(true), window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ZoomOut, window, cx| this.zoom(Some(false), window, cx)),
            )
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| this.zoom(None, window, cx)))
            .on_scroll(cx.listener(|this, event, window, cx| this.on_wheel(event, window, cx)))
            .on_mouse_move(
                cx.listener(|this, event: &gpui_kit::MouseMoveEvent, window, cx| {
                    if this.drag_picture(event.position, event.pressed_button, window, cx) {
                        return;
                    }
                    if this.markdown.is_some() && event.pressed_button.is_some() {
                        cx.notify(); // the view's own scrollbar may be dragged
                        return;
                    }
                    if !this.dragging_thumb {
                        return;
                    }
                    if event.pressed_button == Some(gpui_kit::MouseButton::Left) {
                        this.drag_to(f32::from(event.position.y), window, cx);
                    } else {
                        this.dragging_thumb = false; // released outside the window
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                gpui_kit::MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.dragging_thumb = false;
                    this.end_picture_drag();
                    cx.notify();
                }),
            )
            .size_full()
            .relative()
            .child(select::follow_drag(cx))
            .flex()
            .flex_col()
            .bg(colors.panel_bg)
            .text_color(colors.text)
            .child(
                // The viewer's own level: everything below sizes in rems of it.
                RemScope::new(px(Zoom::get(cx).viewer))
                    .size_full()
                    .relative()
                    .flex()
                    .flex_col()
                    .when(self.picture.is_some(), |this| {
                        this.child(self.render_picture(window, cx))
                    })
                    .when_some(
                        self.markdown.as_ref().filter(|_| self.picture.is_none()),
                        |this, markdown| {
                            this.child(
                                div()
                                    .debug_selector(|| "viewer-markdown".into())
                                    .flex_1()
                                    .min_h_0()
                                    .pl(rems_from_px(MARKDOWN_PADDING))
                                    .py(rems_from_px(PADDING))
                                    // Room for the view's own scrollbar, drawn
                                    // over its right edge.
                                    .child(markdown.element(cx).pr(rems_from_px(MARKDOWN_PADDING))),
                            )
                        },
                    )
                    .when(self.markdown.is_none() && self.picture.is_none(), |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_1()
                                .min_h_0()
                                // The scrollbar sits at the window's edge,
                                // as in Markdown mode; the text keeps its
                                // padding beside it.
                                .pl(rems_from_px(PADDING))
                                .py(rems_from_px(PADDING))
                                .gap(rems_from_px(PADDING))
                                .child(
                                    div()
                                        .id("viewer-text")
                                        .on_mouse_down(
                                            gpui_kit::MouseButton::Left,
                                            cx.listener(|this, event, window, cx| {
                                                this.on_text_mouse_down(event, window, cx)
                                            }),
                                        )
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .cursor_text()
                                        .font_family(mono)
                                        .text_size(rems_from_px(MONO_SIZE))
                                        .line_height(rems_from_px(LINE_HEIGHT))
                                        .children(row_elements),
                                )
                                .child(self.render_scrollbar(window, cx)),
                        )
                    })
                    .child(
                        div()
                            .debug_selector(|| "viewer-status".into())
                            .h(rems_from_px(STATUS_HEIGHT))
                            .flex_none()
                            .px(rems_from_px(10.0))
                            .flex()
                            .items_center()
                            .bg(colors.header_bg)
                            .text_size(rems_from_px(STATUS_TEXT))
                            .text_color(colors.text_secondary)
                            .child(
                                match error {
                                    Some(e) => div()
                                        .text_color(colors.error)
                                        .child(format!("Read error: {e}")),
                                    None => div().child(status),
                                }
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis(),
                            )
                            .when_some(language, |this, language| {
                                this.child(self.language_button(language, cx))
                            })
                            .when(self.temp.is_none(), |this| {
                                this.child(self.reload_button(cx))
                            })
                            .child(self.help_button(cx)),
                    )
                    .when(self.help, |this| this.child(self.render_help(cx))),
            );
        // The popup outside the viewer's key context, so its letters aren't
        // the viewer's keys, and at the UI's zoom, like the Find dialog.
        div()
            .size_full()
            .relative()
            .children(title_bar::strip(self.title.clone(), window, cx))
            .child(
                // Positioned, so it has a definite size for its content.
                div()
                    .absolute()
                    .top(px(title_bar::height(window, cx)))
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .child(viewer)
                    .children(self.render_language(window, cx)),
            )
    }
}

/// `px_at_base` (px at the 16 px base) in px at the viewer level: for
/// arithmetic on the sizes the viewer draws in rems.
fn at_level(px_at_base: f32, cx: &App) -> f32 {
    scaled(px_at_base, Zoom::get(cx).viewer)
}

/// `at_level`, rounded to whole device pixels as gpui's layout rounds the
/// sizes it draws. Unrounded, the difference adds up over the rows, and the
/// mouse hits another row than the one under it.
fn drawn_at_level(px_at_base: f32, window: &Window, cx: &App) -> f32 {
    f32::from(window.pixel_snap(px(at_level(px_at_base, cx))))
}

/// A row's height in px at the viewer level, as drawn.
fn line_height(window: &Window, cx: &App) -> f32 {
    drawn_at_level(LINE_HEIGHT, window, cx)
}

/// The padding around the rows, in px at the viewer level, as drawn.
fn padding(window: &Window, cx: &App) -> f32 {
    drawn_at_level(PADDING, window, cx)
}

fn status_height(window: &Window, cx: &App) -> f32 {
    drawn_at_level(STATUS_HEIGHT, window, cx)
}

/// At the UI level, like every other scrollbar's.
fn scrollbar_width(cx: &App) -> f32 {
    f32::from(crate::scroll_area::scrollbar_width(cx))
}

#[cfg(test)]
pub(crate) mod tests;
