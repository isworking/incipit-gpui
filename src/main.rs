//! The Incipit library window.
//!
//! This client links the `incipit` core crate directly — no FFI, no C ABI, no
//! generated bindings — because GPUI is Rust too. The library is opened on
//! the filesystem backend; remote backends appear as extensions a build links
//! in and registers.

use std::{path::PathBuf, sync::Arc};

mod reader;

use gpui::prelude::*;
use gpui::{
    App, Application, Bounds, Context, IntoElement, PathPromptOptions, Render, SharedString, Window,
    WindowBounds, WindowOptions, div, px, rgb, size,
};
use incipit::{
    epub::text::Block,
    library::{BookQuery, BookSummary, Library},
    storage::fs::FsStorage,
};

use reader::{Chapter, Theme};

/// Where the library lives: `INCIPIT_LIBRARY` if set, else `~/.inci`.
fn library_path() -> PathBuf {
    if let Ok(path) = std::env::var("INCIPIT_LIBRARY") {
        return PathBuf::from(path);
    }

    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());

    PathBuf::from(home).join(".inci")
}

fn open_library(path: &PathBuf) -> Result<Library, String> {
    let storage = Arc::new(FsStorage::new(path.clone()));

    Library::open(storage).map_err(|e| format!("cannot open {}: {e}", path.display()))
}

#[derive(Clone)]
struct OpenBook {
    summary: BookSummary,
    volume_id: String,
    chapters: Vec<(String, String)>, // (title, href)
    chapter: usize,
}

struct LibraryView {
    library: Option<Arc<Library>>,
    books: Vec<BookSummary>,
    status: SharedString,
    selected: Option<uuid::Uuid>,
    reading: Option<OpenBook>,
    blocks: Vec<Block>,
    theme: Theme,
    text_size: f32,
}

impl LibraryView {
    fn new(cx: &mut Context<Self>) -> Self {
        let path = library_path();

        let (library, books, status) = match open_library(&path) {
            Ok(library) => {
                let books = library
                    .list_books(&BookQuery::default())
                    .unwrap_or_default();

                let status = format!("{} book(s) in {}", books.len(), path.display());

                (Some(Arc::new(library)), books, status)
            }
            Err(message) => (None, Vec::new(), message),
        };

        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |view, cx| {
                view.library = library;
                view.books = books;
                view.status = SharedString::from(status);
                cx.notify();
            });
        })
        .detach();

        LibraryView {
            library: None,
            books: Vec::new(),
            status: SharedString::from("opening library…"),
            selected: None,
            reading: None,
            blocks: Vec::new(),
            theme: Theme::Day,
            text_size: 18.0,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(library) = self.library.clone() else {
            return;
        };

        match library.list_books(&BookQuery::default()) {
            Ok(books) => {
                self.status = SharedString::from(format!("{} book(s)", books.len()));
                self.books = books;
            }
            Err(e) => self.status = SharedString::from(format!("cannot list books: {e}")),
        }

        cx.notify();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let Some(library) = self.library.clone() else {
            self.status = SharedString::from("no library is open");
            cx.notify();

            return;
        };

        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(SharedString::from("Import EPUB")),
        });

        cx.spawn(async move |this, cx| {
            let picked = match paths.await {
                Ok(Ok(Some(paths))) => paths,
                _ => return,
            };

            if picked.is_empty() {
                return;
            }

            let imported = cx
                .background_spawn(async move {
                    let mut done = 0usize;
                    let mut failures = Vec::new();

                    for path in picked {
                        match incipit::epub::parser::import_epub(&path)
                            .and_then(|bundle| library.import(bundle))
                        {
                            Ok(()) => done += 1,
                            Err(e) => failures.push(format!(
                                "{}: {e}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            )),
                        }
                    }

                    (done, failures)
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.status = if imported.1.is_empty() {
                    SharedString::from(format!("imported {}", imported.0))
                } else {
                    SharedString::from(format!(
                        "imported {}, {} failed ({})",
                        imported.0,
                        imported.1.len(),
                        imported.1.join("; ")
                    ))
                };

                view.refresh(cx);
            });
        })
        .detach();
    }

    /// Loads a book's first chapter and switches to the reading view.
    fn open_book(&mut self, book: BookSummary, cx: &mut Context<Self>) {
        let Some(library) = self.library.clone() else {
            return;
        };

        let detail: Result<OpenBook, String> = (|| {
            let volumes_json = library
                .list_volumes(book.id)
                .map_err(|e| e.to_string())?;

            let first = volumes_json.first().ok_or("book has no volume")?;

            let volume = library
                .get_volume(book.id, first.id)
                .map_err(|e| e.to_string())?;

            let chapters: Vec<(String, String)> = volume
                .chapters
                .iter()
                .map(|chapter| (chapter.title.clone(), chapter.href.clone()))
                .collect();

            if chapters.is_empty() {
                return Err("volume has no chapters".into());
            }

            Ok(OpenBook {
                summary: book,
                volume_id: first.id.to_string(),
                chapters,
                chapter: 0,
            })
        })();

        match detail {
            Ok(open) => {
                self.reading = Some(open);
                self.load_chapter(cx);
            }
            Err(message) => {
                self.status = SharedString::from(message);
                cx.notify();
            }
        }
    }

    fn load_chapter(&mut self, cx: &mut Context<Self>) {
        let (Some(library), Some(open)) = (self.library.clone(), self.reading.clone()) else {
            return;
        };

        let Some((_, href)) = open.chapters.get(open.chapter) else {
            return;
        };

        let book_id = open.summary.id;
        let volume_id = open.volume_id.clone();
        let href = href.clone();

        let loaded = library.get_contents(book_id, volume_id.parse().unwrap_or_default());

        let blocks = match loaded {
            Ok(contents) => match contents.get(&href) {
                Some(bytes) => incipit::epub::text::to_blocks(bytes),
                None => Vec::new(),
            },
            Err(e) => {
                self.status = SharedString::from(format!("cannot read chapter: {e}"));
                Vec::new()
            }
        };

        let chapter = open.chapter;
        let total = open.chapters.len();

        self.blocks = blocks;
        self.status = SharedString::from(format!("chapter {}/{total}", chapter + 1));

        cx.notify();
    }

    fn turn_chapter(&mut self, delta: i32, cx: &mut Context<Self>) {
        let Some(open) = self.reading.as_mut() else {
            return;
        };

        let target = open.chapter as i32 + delta;

        if target < 0 || target as usize >= open.chapters.len() {
            return;
        }

        open.chapter = target as usize;
        self.load_chapter(cx);
    }

    fn card(&self, book: &BookSummary, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self.selected == Some(book.id);

        let authors = if book.authors.is_empty() {
            "Unknown author".to_string()
        } else {
            book.authors.join(", ")
        };

        let series = book.series.clone();

        div()
            .id(SharedString::from(book.id.to_string()))
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(if selected { rgb(0x38bdf8) } else { rgb(0x27272a) })
            .bg(if selected { rgb(0x0c4a6e) } else { rgb(0x18181b) })
            .cursor_pointer()
            .hover(|style| style.bg(rgb(0x27272a)))
            .on_click(cx.listener({
                let id = book.id;
                let summary = book.clone();

                move |view, _, _, cx| {
                    view.selected = Some(id);
                    view.open_book(summary.clone(), cx);
                }
            }))
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(0xffffff))
                    .child(SharedString::from(book.title.clone())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0xa1a1aa))
                    .child(SharedString::from(authors)),
            )
            .when_some(series, |card, series| {
                card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(0x71717a))
                        .child(SharedString::from(series)),
                )
            })
    }
}

impl Render for LibraryView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(open) = self.reading.clone() {
            return self.render_reader(open, cx).into_any_element();
        }

        self.render_library(cx).into_any_element()
    }
}

impl LibraryView {
    fn render_library(&self, cx: &mut Context<Self>) -> impl IntoElement {

        let books = self.books.clone();

        let grid: Vec<gpui::AnyElement> = books
            .iter()
            .map(|book| self.card(book, cx).into_any_element())
            .collect();

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(0x09090b))
            .text_color(rgb(0xe4e4e7))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(rgb(0x27272a))
                    .child(div().text_lg().child("Incipit"))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(0xa1a1aa))
                                    .child(self.status.clone()),
                            )
                            .child(
                                div()
                                    .id("import")
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(rgb(0x27272a))
                                    .cursor_pointer()
                                    .hover(|style| style.bg(rgb(0x3f3f46)))
                                    .on_click(cx.listener(|view, _, _, cx| view.import(cx)))
                                    .child(div().text_xs().child("Import EPUB")),
                            ),
                    ),
            )
            .child(div().flex_1().p_4().child(
                if grid.is_empty() {
                    div()
                        .text_sm()
                        .text_color(rgb(0x71717a))
                        .child("No books yet. Import an EPUB to get started.")
                        .into_any_element()
                } else {
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_3()
                        .children(grid)
                        .into_any_element()
                },
            ))
    }
}

impl LibraryView {
    fn render_reader(&self, open: OpenBook, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let chapter = Chapter {
            title: self
                .reading
                .as_ref()
                .and_then(|reading| reading.chapters.get(reading.chapter).cloned())
                .map(|(title, _)| title)
                .unwrap_or_default(),
            blocks: self.blocks.clone(),
        };

        let position = format!("{}/{}", open.chapter + 1, open.chapters.len());

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme.background())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.rule())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .id("back")
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .hover(|style| style.bg(theme.rule()))
                                    .text_color(theme.muted())
                                    .on_click(cx.listener(|view, _, _, cx| {
                                        view.reading = None;
                                        cx.notify();
                                    }))
                                    .child(div().text_sm().child("‹ Library")),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.foreground())
                                    .child(SharedString::from(open.summary.title.clone())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted())
                                    .child(SharedString::from(position)),
                            )
                            .child(button("A-", theme, cx, |view, cx| {
                                view.text_size = (view.text_size - 1.0).max(13.0);
                                cx.notify();
                            }))
                            .child(button("A+", theme, cx, |view, cx| {
                                view.text_size = (view.text_size + 1.0).min(28.0);
                                cx.notify();
                            }))
                            .child(button(theme.name(), theme, cx, |view, cx| {
                                view.theme = view.theme.next();
                                cx.notify();
                            })),
                    ),
            )
            .child(reader::render_chapter(&chapter, theme, self.text_size))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_4()
                    .py_2()
                    .border_t_1()
                    .border_color(theme.rule())
                    .child(button("‹ Chapter", theme, cx, |view, cx| {
                        view.turn_chapter(-1, cx);
                    }))
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted())
                            .child(SharedString::from(self.status.clone())),
                    )
                    .child(button("Chapter ›", theme, cx, |view, cx| {
                        view.turn_chapter(1, cx);
                    })),
            )
    }
}

fn button(
    label: &str,
    theme: Theme,
    cx: &mut Context<LibraryView>,
    action: fn(&mut LibraryView, &mut Context<LibraryView>),
) -> impl IntoElement {
    div()
        .id(SharedString::from(label.to_string()))
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .hover(move |style| style.bg(theme.rule()))
        .text_xs()
        .text_color(theme.muted())
        .on_click(cx.listener(move |view, _, _, cx| action(view, cx)))
        .child(SharedString::from(label.to_string()))
}

fn main() {
    Application::new().run(|cx: &mut App| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1100.0), px(760.0)),
                cx,
            ))),
            ..Default::default()
        };

        cx.open_window(options, |_, cx| cx.new(LibraryView::new))
            .expect("failed to open window");

        cx.activate(true);
    });
}
