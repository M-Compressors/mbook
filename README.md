<p align="center">
  <img src="crates/mbook-ui/assets/icon@2x.png" alt="The mbook app icon" width="128" height="128">
</p>

<h1 align="center">mbook</h1>

<p align="center">
  <b>Books a quarter of the size that open before you notice.</b>
</p>

<p align="center">
  A file format for books, a Rust library and converter for it,<br>
  and an app that is your library, reader and editor in one window.
</p>

<p align="center">
  <a href="https://github.com/M-Compressors/mbook/releases/latest"><img src="https://img.shields.io/badge/Download-macOS-000000?style=for-the-badge&logo=apple&logoColor=white" alt="Download for macOS"></a>
  <a href="https://github.com/M-Compressors/mbook/releases/latest"><img src="https://img.shields.io/badge/Download-Windows-0078D4?style=for-the-badge" alt="Download for Windows"></a>
  <a href="https://github.com/M-Compressors/mbook/releases/latest"><img src="https://img.shields.io/badge/Download-Android-3DDC84?style=for-the-badge&logo=android&logoColor=white" alt="Download for Android"></a>
</p>

<p align="center">
  <a href="https://github.com/M-Compressors/mbook/releases/latest"><img src="https://img.shields.io/github/v/release/M-Compressors/mbook?label=release" alt="Latest release"></a>
  <a href="https://crates.io/crates/mbook"><img src="https://img.shields.io/crates/v/mbook" alt="mbook on crates.io"></a>
  <a href="https://github.com/M-Compressors/mbook/actions/workflows/ci.yml"><img src="https://github.com/M-Compressors/mbook/actions/workflows/ci.yml/badge.svg?branch=main" alt="Tests"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg" alt="License: MIT OR Apache-2.0"></a>
</p>

<p align="center">
  Free and open source. Runs on macOS (Apple silicon and Intel), Windows x64 and Android arm64.
</p>

<br>

| 4× smaller | 0.1 ms to open | 1 GB/s | 8 formats in, 8 out |
| :---: | :---: | :---: | :---: |
| A 7.0 MB EPUB became a 1.6 MB mbook file | Title, contents and the list of every resource | Text decoding; a long chapter takes 0.1 ms | EPUB, FB2, PDF, DOCX, CBZ, HTML, Markdown, text |

<p align="center"><sub>One illustrated book, one machine: <a href="https://m-compressors.github.io/mbook/rfcs/0001-mbook-format.html#a-converted-book">how it was measured</a>. Books that are mostly text halve: <a href="https://m-compressors.github.io/mbook/rfcs/0001-mbook-format.html#the-standard-ebooks-catalogue">the Standard Ebooks catalogue</a>.</sub></p>

## Start here

| You want to… | Do this | Read next |
| --- | --- | --- |
| **Read books** | Install the app from [Releases][releases] and import an EPUB, FB2, PDF or Word file. It becomes a compact mbook book in your library. | [The application](#the-application) |
| **Convert books** | `cargo add mbook-converter`: a few lines of Rust turn a book into mbook and back. | [The converter](#the-converter) |
| **Build a reader** | `cargo add mbook` and read a book lazily, one chapter at a time. | [The library](#the-library) |
| **Implement the format** | Read the specification and the reasons behind it. | [RFC 0001][format] |

The full documentation is on [the site][site]; what changed in each release
is in the [changelog](CHANGELOG.md).

## Why mbook

An mbook file holds Markdown chapters, AVIF pictures, SVG drawings, Mermaid
diagrams and KaTeX formulas in one indexed container, compressed with [OpenZL]. It opens
without being read in full, decodes only what is on screen, and needs neither
a web engine nor an XML parser to show.

### For the people who read

- **Small.** Pictures are AVIF and text is compressed by OpenZL, so a book
  needs no second packing step. An illustrated book takes a quarter of the
  disk and of the download, a library of novels about half.
- **Instant.** Opening a book reads a footer, a directory and five small
  tables: 80 µs until the title and a contents of 167 entries are ready. A
  library screen never unpacks a book to show its shelf.
- **Pages that do not jump.** The size of every picture is known before one
  is decoded, so the page is laid out once.
- **Formulas and diagrams that stay sharp.** They are stored as KaTeX and
  Mermaid source, not as pictures of it, and are set in the reader's own
  size and tone.

### For the people who build

- **Only what is on screen.** Every chapter, picture, diagram and formula is
  one independent frame. Jumping to chapter 40 decodes chapter 40, at more
  than a gigabyte per second.
- **Simple to show.** Chapters are GitHub Flavored Markdown without raw
  HTML. No CSS, no scripts, no web engine: a reader is a Markdown view and
  an AVIF decoder.
- **Nothing to parse.** Metadata and navigation are typed columns, not
  JSON, XML or TOML.
- **Hard to break.** Every resource has a checksum, a book carries no code
  to run, and the library and its container are written in Rust without
  `unsafe`.
- **Nothing to lose by trying.** The converter imports eight formats and
  exports the same eight. Unpacked, a book is a folder any Markdown viewer
  can show, and every frame is an ordinary [OpenZL] frame that a stock
  decoder reads.

### What gets in the way elsewhere

| Format | What gets in the way |
| --- | --- |
| EPUB | A ZIP of XHTML and CSS: showing it correctly needs a web engine. |
| FB2 | One XML document: nothing is readable without parsing all of it, and pictures are Base64 text. |
| PDF | Fixed pages: the text does not reflow to the screen it is read on. |
| Markdown in a folder | Easy to write and to render, but not one file, with no metadata and no index. |

mbook keeps the Markdown-and-pictures model and packs it into the *framed*
container of [mopenzl], which gives random access, a checksum per resource
and typed columns.

### Measured

| | EPUB | mbook |
| --- | ---: | ---: |
| File | 7,001,213 B | **1,581,021 B** |
| Pictures | 6,705,021 B | 1,382,138 B |
| Text, metadata and navigation | 247,429 B | 198,883 B |
| Title and contents ready | 164 µs with `rbook` | **80 µs** |
| Largest chapter decoded | not measured | 108 µs for 175 KB |

A technical book of 11 chapters and 45 pictures, converted at the defaults
of `mbook-converter` on an Apple M5 Pro. The pictures shrink because AVIF at
quality 80 is lossy; a book without pictures shrinks far less. The full
table and the conditions are in [RFC 0001][measured].

**Across a whole catalogue.** All 1,552 books of [Standard Ebooks], public
domain classics with a cover each, built as EPUB from their sources and
converted at the same defaults:

| | EPUB | mbook | Change |
| --- | ---: | ---: | ---: |
| Text, all 1,552 books | 406.7 MB | 302.5 MB | −26% |
| Whole files, a sample of 301 books | 354.8 MB | **176.9 MB** | **−50%** |
| Pictures in the sample, mostly covers | 217.7 MB | 73.9 MB | −66% |
| Vector drawings in the sample, 777 SVG | 50.1 MB | 39.7 MB | −21% |

Every book got smaller: from 13% of its EPUB for a short book of poems that
is nearly all cover, to 79% for books whose weight is vector maps and
drawings; 49% at the median. The method and the size of every book are in
[RFC 0001][catalogue].

## The application

`mbook-ui` is a library of books, a reader and an editor in one window.
Install it from [GitHub Releases][releases]: installers for macOS and
Windows, and an APK for Android. Its [guide][app-guide] says what each
screen does.

**Library.** Create a library and books in it, import and export with
format filters from the book menu, and share a book's file through the
system share sheet.

**Reader.**
- A reader that shows a page at a time and turns it alike by a tap, a swipe,
  the wheel or a key, with no line, picture or formula cut between pages;
  it opens a new book where its text begins and lists its landmarks beside
  the contents.
- Pictures fitted to the page, and a full-window picture viewer with zoom.
- Whole-book search, local appearance settings and bundled offline fonts.
- A menu of the system on a right click of the text, with copy, copy link,
  find in book and share; on Android, the text toolbar of the system.

**Editor.**
- Chapter search and a chapter list by title.
- A default Visual view for tables, lists, code, pictures, diagrams and
  formulas, with dialogs that link to a place in the book and put a picture
  into a chapter.
- A Contents section that shows the contents and edits a stored list entry
  by entry, and a Landmarks section that marks where the text begins and
  the other places a reader may look for.
- A picture gallery with encoding controls, and diagram and formula editing
  with syntax highlighting and previews.

**Everywhere.** An interface in English and Russian that follows the
language of the system or the one chosen in the settings; release updates
announced in a banner below the title bar; and an MCP server, off until
turned on in the settings, through which an agent writes and edits the
books of the library without looking at the screen ([Agents (MCP)][app-mcp]).

To run it from source:

```sh
cargo run -p mbook-ui
```

Building for x86 or x86-64 requires NASM. More in its
[README](crates/mbook-ui/README.md).

## The library

`mbook` has two central types. `BookReader` reads a book lazily from
anything that can seek; `Book` is a whole book in memory that can be changed
and written out.

**Read a book** without loading it:

```rust
use mbook::BookReader;

let mut book = BookReader::open("example.mbook")?;
println!("{}", book.meta().title());

for entry in book.toc() {
    println!("{}{}", "  ".repeat(usize::from(entry.level) - 1), entry.title);
}
let first = book.chapters().next().map(|chapter| chapter.id);
if let Some(first) = first {
    let markdown = book.read_chapter(first)?;
}
```

**Write a book** from files:

```rust
use mbook::Book;

let mut book = Book::new("The Example", "en")?;
book.meta_mut().add_author("A. Writer")?;
book.set_cover("img/cover.avif", std::fs::read("img/cover.avif")?)?;
book.add_chapter("ch01.md", std::fs::read_to_string("ch01.md")?)?;
book.save("example.mbook")?;
```

| Cargo feature | Default | Enables |
| --- | --- | --- |
| `read` | yes | `BookReader`, `Book::read`, `Book::open` |
| `write` | yes | `Book::new` and every call that changes, checks or saves a `Book` |

Requires **Rust 1.89 or later**. More examples are in its
[README](crates/mbook/README.md) and its [guide][lib-guide]; every type and
call is in the [API reference][lib-api].

## The converter

`mbook-converter` takes a book as any `Read` or as a byte slice and writes an
mbook file, or hands back a `Book` that can still be changed.

```rust
use mbook_converter::Converter;
use std::fs::File;
use std::io::BufWriter;

let source = File::open("book.epub")?;
let sink = BufWriter::new(File::create("book.mbook")?);
let report = Converter::new().convert(source, sink)?;
for warning in &report.warnings {
    eprintln!("{warning}");
}
```

| Direction | Formats | Cargo features |
| --- | --- | --- |
| Import | EPUB, FB2, PDF, comic archives, Word, HTML, Markdown, plain text | `epub`, `fb2`, `pdf`, `cbz`, `docx`, `html`, `md`, `txt`, all on by default |
| Export | The same eight | `export`, off by default |

- Imported pictures are encoded as AVIF; SVG pictures of EPUB and HTML stay
  vector pictures, cleaned into static drawings by `usvg`.
- Export writes Mermaid diagrams and KaTeX formulas as PNG pictures, the
  landmarks of a book in EPUB, and lists numbered by Word in DOCX. It also
  draws figures as SVG and PNG for the app.
- `inline::extract` moves Mermaid fences and `$…$` of a Markdown text into
  diagram and formula resources; the Markdown import does not use it yet.

More examples are in its [README](crates/mbook-converter/README.md) and its
[guide][converter-guide]; what a conversion keeps and drops is in the
[conversion rules][converter-rules].

## The format

```text
resource 0   format      "MBOOK\0", major, minor
resource 1   meta        key, value
resource 2   resources   kind, path, width, height      one row per resource
resource 3   toc         level, title, resource, offset
resource 4   anchors     resource, offset, name         heading anchors
resource 5…  landmarks, when the book has any; the cover picture; then
             chapters, then pictures (AVIF and SVG), diagrams and formulas;
             a chapter that names other lines follows its own anchor table
index + footer                                          provided by the container
```

The complete rules are in [RFC 0001][format], and the reasons for them in
its [decision records][adr].

## Status

The format and the APIs are drafts and may still change.

| Part | State | What is known |
| --- | --- | --- |
| File format 1.0 | Draft | [RFC 0001][format] and its [decision records][adr]. |
| `mbook` | Complete; on [crates.io](https://crates.io/crates/mbook) | Implements the whole of RFC 0001 and of [its API][lib-api]: lazy reading, loading into memory, creating, editing, checking and writing, including chapter anchor tables, diagram and formula sources, text blocks and vector pictures. Tested against files built by hand and against real AVIF pictures. |
| `mbook-converter` | Working; on [crates.io](https://crates.io/crates/mbook-converter) | Implements [its API][converter-api]. Tested against sources its tests build in memory, not yet against a collection of real books. The limits of each format are in [its conversion rules][converter-status]. |
| `mbook-ui` | First version | Everything listed under [The application](#the-application). Tested in headless windows and on macOS with an imported book. The Android build, on the platform of gpui-mobile, starts and shows the library on a phone; exporting books and the text toolbar of the reader there are untried. Remaining platform and accessibility checks are on [its status page][app-status]. |

## Documentation

The [site] is built from [`docs/`](docs/) and keeps two kinds of document
apart:

| | Where | What it is |
| --- | --- | --- |
| **The format** | [RFC 0001][format] and its [decision records][adr] | The specification: what a file must contain, and why. It binds every implementation. |
| **The crates** | [`mbook`][lib], [`mbook-converter`][converter], [`mbook-ui`][app] | A guide, a reference and the design of each crate. They describe this code and change with it. |

The README of each crate holds its examples and a summary of those pages.

## Working on mbook

| Path | Contents |
| --- | --- |
| [`docs/`](docs/) | The documentation, an mdBook published at the [site]: the format under [`rfcs/`](docs/src/rfcs/), and one folder of pages per crate. |
| [`crates/mbook/`](crates/mbook/) | The library. |
| [`crates/mbook-converter/`](crates/mbook-converter/) | The converter from and to EPUB, FB2, PDF and other formats. |
| [`crates/mbook-ui/`](crates/mbook-ui/) | The reading application, built with GPUI Kit. |
| [`crates/mbook-android/`](crates/mbook-android/) | The Android shell of the application and the script that builds its APK. |

The checks every change passes:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
mdbook serve docs --open
```

The documentation needs [mdBook] and [mdbook-mermaid]; run
`mdbook-mermaid install docs` once before the first build.

Bug reports, format feedback and code are welcome. See
[CONTRIBUTING.md](CONTRIBUTING.md) for how changes are made and checked, the
[Code of Conduct](CODE_OF_CONDUCT.md), and [SECURITY.md](SECURITY.md) for
reporting vulnerabilities privately.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.

[releases]: https://github.com/M-Compressors/mbook/releases/latest
[site]: https://m-compressors.github.io/mbook/
[format]: https://m-compressors.github.io/mbook/rfcs/0001-mbook-format.html
[adr]: https://m-compressors.github.io/mbook/rfcs/adr/overview.html
[measured]: https://m-compressors.github.io/mbook/rfcs/0001-mbook-format.html#a-converted-book
[catalogue]: https://m-compressors.github.io/mbook/rfcs/0001-mbook-format.html#the-standard-ebooks-catalogue
[Standard Ebooks]: https://standardebooks.org
[lib]: https://m-compressors.github.io/mbook/mbook/index.html
[lib-guide]: https://m-compressors.github.io/mbook/mbook/guide.html
[lib-api]: https://m-compressors.github.io/mbook/mbook/api.html
[converter]: https://m-compressors.github.io/mbook/mbook-converter/index.html
[converter-guide]: https://m-compressors.github.io/mbook/mbook-converter/guide.html
[converter-api]: https://m-compressors.github.io/mbook/mbook-converter/api.html
[converter-rules]: https://m-compressors.github.io/mbook/mbook-converter/conversion.html
[converter-status]: https://m-compressors.github.io/mbook/mbook-converter/conversion.html#what-is-implemented
[app-guide]: https://m-compressors.github.io/mbook/mbook-ui/guide.html
[app-status]: https://m-compressors.github.io/mbook/mbook-ui/status.html#what-is-implemented
[app]: https://m-compressors.github.io/mbook/mbook-ui/index.html
[app-mcp]: https://m-compressors.github.io/mbook/mbook-ui/mcp.html
[mopenzl]: https://github.com/M-Compressors/mopenzl
[OpenZL]: https://github.com/facebook/openzl
[mdBook]: https://github.com/rust-lang/mdBook
[mdbook-mermaid]: https://github.com/badboy/mdbook-mermaid
