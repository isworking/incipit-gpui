# Incipit for desktop (GPUI)

A desktop client for [Incipit](https://github.com/isworking/incipit), built with
GPUI, the UI framework Zed uses. GPUI renders through the GPU and runs on macOS
and Linux from one codebase.

This client links the `incipit` core crate directly. GPUI is Rust, so there is
no FFI layer, no generated bindings and no C ABI between the UI and the library.

## Status: scaffold

Working today:

- Opens a library from `INCIPIT_LIBRARY` or `~/.inci`, creating it if absent.
- Lists books with title, authors and series.
- Imports EPUB files through the system file picker, several at once.

Not built yet:

- The reader. Paginated chapters, page turns, themes and typography follow the
  Play Books reading model used by the macOS client.
- Cover art in the grid. Core can serve the bytes already (`get_assets` plus
  `get_object`); the card renderer does not load them yet.
- Search, sorting and collections in the UI.

## Build

```
cargo build
cargo run
```

Set `INCIPIT_LIBRARY` to point at a library directory other than `~/.inci`.

## Layout

`src/main.rs` holds the whole UI: a `LibraryView` that owns the library handle
and the book list, plus a card per book.

## Related

- [incipit](https://github.com/isworking/incipit): the format and Rust core.
- [incipit-macos](https://github.com/isworking/incipit-macos): the native
  SwiftUI client.
