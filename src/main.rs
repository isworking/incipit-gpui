//! The Incipit library window.
//!
//! This client links the `incipit` core crate directly — no FFI, no C ABI, no
//! generated bindings — because GPUI is Rust too. The library is opened on
//! the filesystem backend; remote backends appear as extensions a build links
//! in and registers.

use std::{path::PathBuf, sync::Arc};

use gpui::prelude::*;
use gpui::{
    App, Application, Bounds, Context, IntoElement, PathPromptOptions, Render, SharedString, Window,
    WindowBounds, WindowOptions, div, px, rgb, size,
};
use incipit::{
    library::{BookQuery, BookSummary, Library},
    storage::fs::FsStorage,
};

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

struct LibraryView {
    library: Option<Arc<Library>>,
    books: Vec<BookSummary>,
    status: SharedString,
    selected: Option<uuid::Uuid>,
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

                move |view, _, _, cx| {
                    view.selected = Some(id);
                    cx.notify();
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
