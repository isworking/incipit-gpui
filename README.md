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
- Reader: chapters rendered from core's styled text blocks, chapter
  navigation, day/sepia/night themes, text size controls. Text scrolls.

Not built yet:

- Page-level pagination in the reader (the Swift client has it), page-turn
  animation.
- Cover art in the grid, and cover generation for books without one.
- Search field, sorting and collections in the UI. Core supports all three.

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
