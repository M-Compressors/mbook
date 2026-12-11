# mbook-ui

A reading application for [mbook](https://github.com/M-Compressors/mbook)
files: a library of books, a reader and an editor, built with GPUI Kit.

- **Your books, smaller.** Import an EPUB, FB2, PDF, comic archive, Word,
  HTML, Markdown or text file and it becomes an mbook file; an illustrated
  7.0 MB EPUB [became 1.6 MB][measured]. Export gives any of the same
  formats back.
- **No waiting.** A book opens from five small tables and each chapter is
  decoded on its own, off the main thread.
- **No web engine inside.** Chapters are Markdown, pictures are AVIF or SVG,
  formulas and diagrams are drawn from their source in the size and tone of
  the page.
- **Reader and editor in one.** What the editor previews is what the reader
  shows.

**[Using the application][guide]** · [Architecture][architecture] · [Appearance and accessibility][appearance] · [Android][android] · [Status][status] · [Design][design]

## Install

Installers for macOS (arm64 and x86-64) and Windows (x86-64), and an APK for
Android 8.0 or later on arm64, are on
[GitHub Releases](https://github.com/M-Compressors/mbook/releases). The
desktop installers are signed with a self-signed certificate, so Gatekeeper
and SmartScreen warn at the first start. The APK installs once installing
apps from that source is allowed. There is no Linux or iOS build yet.

## Run from source

```sh
cargo run -p mbook-ui
```

Requires Rust 1.100 or later. The AVIF decoder requires NASM at build time
on x86 and x86-64. The executable is called `mbook`.

| Cargo feature | Default | Enables |
| --- | --- | --- |
| `self-update` | yes | Checking the releases of the repository for a newer version and installing it; a build for a store or a package manager leaves it off |
| `visual` | no | Rendering every screen to a PNG file in a headless window, for `tests/visual.rs` |

The Android application is the shell `crates/mbook-android` around the same
library. With the Android SDK, the NDK and a JDK installed, this builds a
signed APK into `target/android/` ([Android][android] lists what it needs):

```sh
rustup target add aarch64-linux-android
crates/mbook-android/android.sh apk
```

## What it does

| Screen | What you do there |
| --- | --- |
| **Library** | Keep books as covers on a shelf, search and sort them, add files with `+`, by dropping them on the window or by opening them with mbook from a file manager, create a new book, export one in any of eight formats, send its file through the share sheet of the system |
| **Reader** | Read a page at a time, turned alike by a tap, a swipe, the wheel or a key, with no line, picture or formula cut between pages, from where the text begins, follow links and footnotes and return, go to the notes, the glossary or the index the book marks, open a picture or a diagram over the whole window and zoom it, search the whole book, copy, share or look up selected words from a right-click menu or the Android text toolbar, choose typeface, size and one of five page tones |
| **Editor** | Write chapters as blocks, as Markdown source or side by side with a preview; put in pictures, links, diagrams and formulas; edit the details, the cover, the contents and the landmarks; see what `Book::check` reports |
| **Settings** | Typography, page tone, the language of the interface (English or Russian, by default the one of the system), its size, motion and updates |
| **Agents** | Turn on the MCP server in the settings and copy the configuration of Claude Code, Cursor or Codex: an agent then lists the library, writes and edits chapters, adds pictures, diagrams and formulas, checks and saves a book, and the window asks before it removes anything ([Agents (MCP)][mcp]) |

The layout follows the width of the window, not the platform: below 600 px
it is a stack of screens with a bar at the bottom, from 960 px a sidebar
beside the content.

| Key | Action |
| --- | --- |
| The platform's Open, Save, Find, Settings | The same in the application |
| Page Up, Page Down, Home, End | Move in a chapter |
| The platform's bracket keys | Previous and next chapter |
| Space | Turn a page |
| `+`, `-`, `0` | Zoom in, zoom out and fit a picture opened over the window |
| Escape | Close a picture or a panel; return to the previous passage; go back |

## How it is built

- **The interface never waits for a book.** Everything that reads a file
  runs on the background executor of GPUI; what decodes, parses, converts or
  encodes runs on a pool of `rayon` with half the threads of the system,
  which the executor awaits. The main thread only draws and reacts.
- **Reading is lazy.** The reader holds a `BookReader` and decodes the
  chapter and the pictures that are on screen. The editor holds a whole
  `Book`, owned by one background task that applies commands in order.
- **The mbook files are the source of truth.** The catalogue is a `redb`
  database that can be rebuilt from the files; a lost catalogue costs
  reading places and settings, not books.
- **A failed import or save loses nothing.** A file enters the library, and
  replaces a book, only by a rename.
- **The modules follow Feature-Sliced Design**: `app`, `pages`, `widgets`,
  `features`, `entities`, `shared`. The binary is a thin shell around
  `mbook_ui::run`.

```text
<data dir>/mbook/
    catalog.redb            the catalogue: books, reading places, settings
    books/<key>.mbook       one file per book
<cache dir>/mbook/          may be deleted at any time
    covers/<key>.jpg        thumbnails of covers
    share/                  books handed to the share sheet, until the next start
```

## Testing

```sh
cargo test -p mbook-ui --locked
cargo test -p mbook-ui --features visual --test visual --profile screens --locked
```

The second command renders every screen into `target/visual/` for a person
to look at; with `MBOOK_VISUAL_LANGUAGE=ru` it renders them in Russian into
`target/visual/ru/`. The renderer exists on macOS only. The profile
`screens` of the workspace optimises the dependencies, which makes the run
about five times faster; the test also runs in the `test` profile.

## Status

A first version. Screen-reader use, native builds on Windows and Linux, and
picking, exporting and sharing books on Android still need verification; [Status and verification][status] lists what
exists, where it falls short of the design and how it was checked.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

[guide]: https://m-compressors.github.io/mbook/mbook-ui/guide.html
[architecture]: https://m-compressors.github.io/mbook/mbook-ui/architecture.html
[appearance]: https://m-compressors.github.io/mbook/mbook-ui/appearance.html
[android]: https://m-compressors.github.io/mbook/mbook-ui/android.html
[status]: https://m-compressors.github.io/mbook/mbook-ui/status.html
[mcp]: https://m-compressors.github.io/mbook/mbook-ui/mcp.html
[design]: https://m-compressors.github.io/mbook/mbook-ui/design.html
[measured]: https://m-compressors.github.io/mbook/rfcs/0001-mbook-format.html#a-converted-book
