# Design

Which decisions are confirmed, which crates read each format, what the design
costs, and the choices behind it.

## What is settled

The format author settled the points below on 2026-11-21. Every other detail
of this section is *proposed* and listed again under
[Settled and open questions](#settled-and-open-questions) where a choice is
open.

| Decision | Status |
| --- | --- |
| The crate converts EPUB, FB2, PDF, CBZ, DOCX, HTML, Markdown and plain text into mbook | Confirmed |
| Mobipocket is not converted until a maintained crate reads it | Confirmed |
| One Cargo feature per import format; every import format enabled by default | Confirmed |
| Conversion from an I/O source and from a byte slice | Confirmed |
| Formats are read by established crates such as `unpdf` | Confirmed |
| Pictures are encoded as AVIF by `image` with its `avif` feature, which uses `ravif` and `rav1e`; dependencies under BSD licenses are accepted | Confirmed |
| A link to an element that is not a heading keeps its target: the converter writes an anchor definition in front of it ([ADR-0008](../rfcs/adr/0008-chapter-anchor-tables.md), [ADR-0009](../rfcs/adr/0009-anchor-definitions.md)) | Confirmed |
| A source without an identifier gets a UUID version 5 computed from its bytes as `id` | Confirmed |
| A source without a title or a language gets `Untitled` and `und`, each with a warning | Confirmed |
| A PDF without a text layer is converted page by page into pictures | Confirmed |
| A comic archive has one chapter per folder | Confirmed |
| Two kinds of source, `Read` and a slice; no entry point for `Read + Seek` | Confirmed |
| Pictures are encoded with quality 80 and speed 6 unless the options say otherwise | Confirmed |
| Encoding the pictures in parallel is behind the opt-in `rayon` feature | Confirmed on 2026-11-24 |
| Chapters are read by `pulldown-cmark`, with `markdown` for the texts it cannot be trusted with; `mbook` keeps `markdown` alone, and the format is unchanged | Confirmed on 2026-12-11 |
| The `rayon` feature also reads the sections on all cores | Confirmed on 2026-12-11 |
| A contents entry of the source that does not lead to a heading leads to the nearest heading above its target | Confirmed |
| The landmarks of a source become landmarks of the book ([ADR-0010](../rfcs/adr/0010-landmarks.md)) | Confirmed |
| Streaming means a `Read` as the source and a `Write` as the sink; the book is held in memory while it is converted ([Sources and memory](conversion.md#sources-and-memory)) | Confirmed |

## Dependencies

Every dependency was checked on 2026-11-21 against crates.io and its
repository, and those of figures on 2026-11-22: the version in use is the
latest one unless the notes say otherwise, and the column "Last release"
shows how alive the crate is.

| Need | Crate | License | Last release | Notes |
| --- | --- | --- | --- | --- |
| PDF to Markdown, pictures, outline, pages as pictures | `unpdf` 0.57, without default features, with `raster` | MIT | 2026-11 | Headings are found per page, by font size. Pictures are listed per page, not where they are drawn, and those under 64 pixels are left out. |
| EPUB package, spine, navigation, resources; the EPUB export | `rbook` 0.7, without default features; with `write` under `export` | Apache-2.0 | 2026-11 | Reads and writes EPUB only; Mobipocket and KF8 are announced. Writes a `dc:date` of the time of writing when the book has none, and its name as the generator. Replaced `epub-builder` 0.8 as the EPUB writer on 2026-12-08, see below. |
| HTML to Markdown (EPUB, HTML) | `htmd` 0.6 | Apache-2.0 | 2026-11 | Writes the Markdown, with its own escaping; see below. |
| XML events (FictionBook, `ComicInfo.xml`) | `quick-xml` 0.42 with `encoding` | MIT | 2026-08 | |
| Word to Markdown | `undoc` 0.31, with `docx` only | MIT | 2026-11 | Headings need an outline level in their style. Bookmarks are not read, so links inside a document become text. Notes are plain text. A nested item is indented by two spaces a level, whatever the marker of its parent; see "Nested items of a Word list" below. Only `w:start` of a numbering is read, not an override of it. |
| ZIP archives | `zip` 9 | MIT | 2026-11 | |
| Dialect parsing with byte offsets | `markdown` 1.0.0 | MIT | 2025-04 | Already used by `mbook`; the reference for the texts `pulldown-cmark` cannot be trusted with. |
| Fast parsing with byte offsets | `pulldown-cmark` 0.13, without default features | MIT | 2026-11 | Already used by the writers. No extended autolinks, and a second definition of a label is not reported; see [Markdown](conversion.md#markdown). |
| Picture decoding and AVIF encoding | `image` 0.25 with `avif`, which encodes through `ravif` 0.13 and `rav1e` 0.8 | MIT OR Apache-2.0; BSD-3-Clause; BSD-2-Clause | 2026-03 | |
| Encoding pictures in parallel (`rayon`) | `rayon` 1.10 | MIT OR Apache-2.0 | 2026-11 | Already in the tree: `image`, `ravif` and `rav1e` encode a picture on its pool. |
| Base64 (pictures of FictionBook and of `data:` addresses) | `base64` 0.23 | MIT OR Apache-2.0 | 2026-08 | |
| Names of headings by GitHub's rule (Markdown) | `github-slugger` 0.1 | MIT | 2023-06 | One release; a port of a frozen algorithm. Already used by `mbook`. |
| The order of the pages of a comic | `alphanumeric-sort` 1.5 | MIT | 2026-07 | |
| Unicode NFC | `unicode-normalization` 0.1 | MIT OR Apache-2.0 | 2026-10 | |
| Text encodings | `encoding_rs` 0.8, `chardetng` 1 | Apache-2.0 OR MIT | 2026-10, 2026-03 | |
| Name-based UUID | `uuid` 1 with `v5` | Apache-2.0 OR MIT | 2026-11 | Already in the workspace. |
| Error types | `thiserror` 2 | MIT OR Apache-2.0 | 2026-09 | Already in the workspace. |
| Mermaid diagrams as SVG (`export`) | `merman` 0.12, without default features, with `all-diagrams`, `svg`, `layout-cytoscape` and `layout-dagre` | MIT OR Apache-2.0 | 2026-12 | Without ELK, whose layout is EPL-2.0. Since 0.12 the dagre layout of flowcharts is a feature of its own, on `dugong` (MIT OR Apache-2.0); without it a flowchart asks for ELK and is not drawn. Without math in labels. Moved from `mbook-ui` on 2026-11-22. |
| KaTeX formulas as SVG (`export`) | `ratex-parser`, `ratex-layout`, `ratex-types`, `ratex-svg` with `embed-fonts`, `ratex-font`, `ratex-unicode-font` 0.1 | MIT | 2026-11 | Glyphs as outlines. Moved from `mbook-ui`. |
| Glyph metrics of system fonts; the configuration of `merman` and the walk over a parsed formula (`export`) | `ab_glyph` 0.2, `serde_json` 1 | Apache-2.0; MIT OR Apache-2.0 | 2025-09, 2026-10 | Moved from `mbook-ui`. |
| Reading SVG pictures of a source and writing them back as static drawings, or drawing them (`epub`, `html`); rasterising a drawn figure or a vector picture for the writers (`export`) | `resvg` 0.49 with `text`, `system-fonts`, `memmap-fonts` and `raster-images`, and the `usvg` it re-exports | Apache-2.0 OR MIT | 2026-12 | The version the workspace shares with the application. Its `text` feature brings the writer of `usvg` (`Tree::to_string`), which turns a document into a vector picture with no dependency of its own. `raster-images` draws the PNG or JPEG written into an SVG document, as in the cover of every book of Standard Ebooks. `usvg` reads any file an `<image>` names by its path; `svg.rs` replaces that resolver with one that reads nothing from disk and checks the header of a written picture against the limit of pixels first. |
| Reading the path data `usvg` writes, to write it again with relative coordinates (`epub`, `html`) | `svgtypes` 0.16 | Apache-2.0 OR MIT | 2026-12 | The version `usvg` depends on, so the build gains no crate. It parses path data and has no writer since 0.9; the writer is `svg/path_data.rs`. Ruled out for writing: `oxvg_path` 0.0.10, the port of SVGO's `convertPathData` (MIT), which needs its `geometry` feature and `geo` and `rstar` for any path, rounds to a fixed number of decimals, and wrote 25% more than the own writer on four illustrations of Standard Ebooks while changing 107,166 pixels of one at two decimals; `kurbo`'s `BezPath::to_svg`, which writes absolute coordinates at full precision; the `coordinates_precision` of `usvg`, which keeps them absolute. |

The format author accepted dependencies under BSD-2-Clause and BSD-3-Clause
on 2026-11-21: they ask only that the license text is kept. `image` itself
contains no AV1 encoder, so its `avif` feature cannot be had without `ravif`
and `rav1e`.

**One mechanism is written in this crate: escaping text as Markdown**, about
forty lines in `markdown.rs`, used where a front end writes Markdown itself
(FictionBook, plain text, comic archives). What must be escaped is a rule of
the mbook dialect, not of Markdown in general: a single tilde marks
strikethrough, and the parser that decides is `markdown` 1.0.0. The function
is tested against that parser. `comrak` and `pulldown-cmark-to-cmark` write
Markdown for their own parsers and dialects, and would add a second Markdown
implementation to the dependency tree.

**HTML is written as Markdown by `htmd`**, including its escaping, which was
checked against the dialect: a lone tilde, emphasis marks, the starts of
headings, lists and quotes, brackets and literal tags all come back as text.
`xhtml.rs` adds what Markdown output would otherwise lose, as handlers of
`htmd` and as edits of the Markdown it wrote:

| Added here | Why `htmd` alone is not enough |
| --- | --- |
| `script`, `style`, forms and embedded objects are skipped | Their content would be written as text. |
| `s`, `strike`, `del` as `~~…~~` | Written as plain text. |
| Marks for elements with an `id` | Identifiers are dropped. |
| Footnotes of EPUB | Not recognised. |
| A caption of a figure as the title of its picture | Written as a separate paragraph. |
| A table without a header row | Written as paragraphs; here its first row becomes the header. |
| `pre` without `code`, and pictures inside `svg` | Not handled. |
| A `!` in front of an element with an `id` is escaped | The mark stands in front of the element while `htmd` writes it, so `htmd` does not see that a `[` follows the `!`; without the escape, `!` and a link make a picture. |
| `MarkupDropped` for `sub`, `sup`, `u` and merged cells | Dropped silently. |
| A line break inside a heading or a cell becomes a space | It would break the heading or the row. |

Two properties of `htmd` shape that code. A handler is registered for a list
of element names, there is no handler for every element, so the same handler
is registered for about a hundred names, and an element with a name outside
that list cannot be marked. And a handler must be `'static`, so it cannot
call the mappings of links and pictures that a front end supplies: handlers
leave the addresses as they are, and the mappings are applied afterwards, to
the Markdown, by the same code that the assembler uses.

**Mobipocket is not converted** (decided by the format author on
2026-11-21). A front end was written on `mobi` 0.8 and removed again. The
crate has had no release since 2022 and depends on the unmaintained
`encoding` 0.2. Writing against it showed more: its record access slices
without checking and panics on a damaged file, its text accessor drops the
last text record, and its PalmDOC decompressor shortens a match that is
longer than its distance, which shifts every byte offset after it. Only its
header parser could be used; cutting the records and unpacking the text had
to be written here, which is a parser of a binary format in all but name.
No other crate with a permissive license reads the format: `boko` is under
the GPL, and `rbook` has only announced it.

**The structure of FictionBook is read by this crate**, as events of
`quick-xml` (decided by the format author on 2026-11-21). The `fb2` crate was
used first and dropped: it has had no release since 2023, pins `quick-xml`
0.30, fails on a whole document for a series number such as `1.5` or for an
empty `body`, and loses the order between the text of a section and its
subsections.

Crates that were looked at and ruled out:

| Crate | Why it does not fit |
| --- | --- |
| `fb2` 0.4 | Unmaintained since 2023; the defects above. |
| `mobi` 0.8 | Unmaintained since 2022; the defects above. |
| `palmdoc-compression` 0.3 | Would replace one of the three parts `mobi` gets wrong; last release 2024, about 200 recent downloads. Not evaluated. |
| `natord` 1 | No release since 2015; replaced by `alphanumeric-sort`. |
| `ebook-rs` 0.19 | Reads FictionBook, Mobipocket and KF8, but is three months old with 66 releases, cannot switch formats off, and always brings `aes`, `regex`, `whatlang`, `serde_json` and `parking_lot`. Its source was not read. |
| `epub` 2.1 | GPL-3.0-or-later. |
| `html2md` 0.2 | GPL-3.0-or-later. |
| `boko` 0.6 | GPL-3.0-or-later, and needs Rust 1.91. |
| `html-to-markdown-rs` 3 | Needs Rust 1.99. |
| `kreuzberg` 4, `hayro` 0.9 | Need Rust 1.91 and 1.92. |
| `mdka` 3.3 | No hook to rewrite a link or a picture; writes raw `<a id>` and `<br>`. |
| `anytomd` 1.3 | No EPUB, FB2 or PDF; no hook for links; brings an HTTP client by default. |
| `pdf-extract`, `lopdf` | Plain text without headings, tables or an outline; `unpdf` gives all three. |

## Drawbacks

- **Memory is the size of the book, not of a window.** The whole `Book`
  exists before the first byte is written, and for most formats the source
  is held as well.
- **AVIF encoding dominates the time.** The pure-Rust encoder needs seconds
  for a large page; a comic of several hundred pages takes minutes. The
  `rayon` feature spreads the pictures over the cores; a small picture alone
  keeps only a few of them busy.
- **Two Markdown parsers read a chapter.** `pulldown-cmark` is fast and
  `markdown` is exact. Where the two read a text differently, only the cases
  that are known send it to `markdown`; they were found by comparing both
  on texts put together from many kinds of blocks, which a test keeps doing.
  A text whose reading differs in a way not yet known would be read by
  `pulldown-cmark`, and `Book::check` still parses every chapter with
  `markdown` at the end.
- **The dependency tree is large with default features**: an AV1 encoder,
  an HTML parser, two versions of `quick-xml`, a PDF parser.
- **The quality of a conversion is the quality of the front-end crate.** A
  PDF has no chapters or paragraphs of its own; what `unpdf` reconstructs is
  what the book contains.
- **A link is kept to the block, not to the word.** A link to an element
  inside a paragraph leads to the start of that paragraph, a link to a row
  of a table to the table, and a contents entry that does not name a heading
  to the heading above its target.
- **One build per feature.** The completion checks of the repository run
  Clippy, the tests and the documentation once for every format alone.
- **Four entry points for one operation**, because Rust cannot choose
  between a `Read` and a slice by itself.

## Rationale and alternatives

| Decision | Chosen | Rejected | Why |
| --- | --- | --- | --- |
| Where formats are parsed | An established crate per format | Parsers of this crate over `zip` and `quick-xml` | Decided by the format author. Less code to keep correct; the cost is memory and a larger tree. |
| What a front end returns | A draft in the source's terms; one assembler | Each front end builds a `Book` | Paths, links, the dialect and pictures would be implemented once per format. |
| Result of a conversion | A `Book`, then `Book::write` | A writer that emits resources while the source is read | Decided by the format author: a `Read` in and a `Write` out is enough. The tables are the first resources of a file and describe everything after them; `mbook` writes only from a `Book`. |
| Sources | `Read` and `&[u8]` | Paths | A caller opens a file in one line; a stream has no path. |
| | | One entry point over a `Source` enum | `&[u8]` is itself a `Read`, so a conversion from both cannot be chosen by a trait. |
| Sources that could seek | Buffered like any `Read` | A third entry point for `Read + Seek` | Decided by the format author: the API stays at two kinds of source. A caller that minds the copy maps the file into memory and passes the slice. |
| Finding the format | From the content | From a file extension | Streams have no names, and extensions are wrong often enough. |
| A disabled format | The variant stays; `Error::FormatDisabled` | Variants behind `cfg` | A `match` on `Format` would change with the feature set, and the error could not say what is missing. |
| Pictures | Encoded by this crate | An encoder supplied by the caller | Works without setup. A trait for other encoders can be added without breaking the API. |
| AVIF encoder | `rav1e`, through `ravif` and the `avif` feature of `image`; pure Rust | `libavif` or `libaom` | Decided by the format author. No C toolchain, and one crate both decodes the source pictures and encodes the result; slower than the C encoders, which are under BSD licenses as well. |
| Constructs that cannot be kept | Dropped with a warning | An error | A book without one table is more useful than no book. |
| Links to elements that are not headings | Kept, as anchor definitions in the target chapter | Sent to the nearest heading | Decided by the format author, who changed the format for it ([ADR-0008](../rfcs/adr/0008-chapter-anchor-tables.md), [ADR-0009](../rfcs/adr/0009-anchor-definitions.md)). |
| Missing title or language | A stand-in value and a warning | An error | The caller can correct a `Book`; it cannot correct a failed conversion. |
| Final validation | `Book::check` of `mbook` | Checks of this crate | One definition of a valid book. |
| Export input | A borrowed `Book` | A second set of stream and slice entry points | A caller can export an edited in-memory book. `Book::open` or `Book::read` can load a saved one. |
| Export writers | `rbook`, `docx-rs`, `krilla`, `xmlwriter` and the Markdown serializers of `pulldown-cmark` and `pulldown-cmark-to-cmark` | Hand-built ZIP and PDF document packages or shelling out to a converter | The libraries handle the formats and work without an installed converter. |
| Nested items of a Word list | Before `undoc` renders the document, the level of every item in its model is set to the one whose two spaces a level reach the text of the parent item: one more level under `- `, two under `1. ` or `10. ` | Reindenting the Markdown `undoc` renders; rendering the lists without `undoc`; leaving it to `undoc` | CommonMark nests an item only when it is indented as far as the text of its parent, and `undoc` indents two spaces a level, which is enough under a bullet only, so an item under a number joined the list of its parent and a bullet under a number split that list in three. In the rendered text an item cannot be told from a line of text that starts with spaces, and rendering lists here would repeat the escaping and the runs of `undoc`. The model is public and the level is used only for the indent. The cost is a dependence on the two spaces a level of `undoc` 0.31, which the tests of the importer check. |
| Lists in an exported Word document | Word numbering: one abstract numbering for each list of the book, with its start in the level of the list, and every paragraph of an item a paragraph of its own | Paragraphs with the marker as text; one numbering for all lists, restarted with an override of the level | With the marker as text an item had no indent, a tight nested list ran into the paragraph of its parent, and a document read back had text where the lists were. Word continues counting across the numberings of one abstract numbering unless it is overridden, and `undoc` does not read the override, so a list that starts at 3 would come back from 1. One numbering for each list costs a few hundred bytes of `numbering.xml` per list. |
| The EPUB writer | `rbook` with its `write` feature, already the EPUB reader | `epub-builder` 0.8, the earlier writer | `epub-builder` 0.8 depends on `zip` 6, which is under five advisories (GHSA-m665-v7pm-7grj, GHSA-q7v9-x93c-xqv3, GHSA-8hxf-qr8p-62x4, GHSA-hjqx-j4rw-g7xv, GHSA-9hj8-73fh-9963) and has no release on `zip` 9. A writer that the crate depends on already for reading brings no new dependency, and `zip` 9 is the one the importers use. `rbook` lists landmarks as entries of the table of contents with any type and any link, so the archive no longer has to be rewritten after it is written. |
| Landmarks in an EPUB | Two roots of the table of contents of `rbook`: landmarks of EPUB 3 with the types of the structural semantics vocabulary, which give the navigation, and landmarks of EPUB 2 with the types of the guide, which give the guide; a kind that the guide has no type for is `other.` and its type of EPUB 3 | One root, whose types `rbook` would write into both; leaving a kind without a guide type out of the guide, the earlier behaviour | The two vocabularies differ for `start`, `title-page`, `acknowledgements`, `notes` and the lists, and the guide of `rbook` writes the type it is given. OPF 2.0.1 names `other.` for a type it does not define, and a guide is never empty when the book has a landmark the guide would otherwise not list. |
| Contents in an EPUB | The entries of the book in one tree, nested by their levels; a chapter without an entry listed by its number | One entry per chapter with the entries of the chapter under it, as `epub-builder` wrote them | The book has one table of contents whose levels are its structure; an entry per chapter repeated the title of the first entry and moved an entry of level 2 under the chapter it points into. The number keeps every chapter reachable and the list of the navigation document from being empty. |
| CBZ pages | Rasterize the paginated edition with `unpdf` | Export only embedded pictures | A text-only book also produces readable pages. |
| Encoding pictures in parallel | Behind the opt-in `rayon` feature: the pictures the chapters show are found first, encoded on the `rayon` pool in runs of at most 32,000,000 declared pixels, and stored in the order of first use | Always in parallel; encoding as each chapter shows a picture, as without the feature; `std::thread::scope` | Decided by the format author to put it behind a feature. Measured on a 7 MB EPUB with 45 pictures (25.5 megapixels in all, the largest 1.9) on an Apple M-series processor with the NEON assembly of `rav1e`: 3.9 s before, 2.6 s with it on eight threads, 5.6 s and 4.3 s on four; the bytes are the same. `rav1e` already works on the pool of `rayon`, so one pool shares the cores between pictures and within one; threads of their own would compete with it. The budget keeps the memory of a run near that of one picture at the limit of `max_picture_pixels`; it is a constant, not an option, and was chosen without a measurement of memory. The price is a second walk over each chapter to find its pictures. |
| SVG pictures of a source | Kept as vector pictures, read and written back by `usvg`; drawn as AVIF when they hold a raster picture, when they are the cover, or with `PictureOptions::vectors` off | Drawn as AVIF always, the earlier behaviour; stored as they come; checked against an allowlist of elements | Asked for by the format author on 2026-12-11 ([ADR-0013](../rfcs/adr/0013-vector-pictures.md)). `usvg` writes only what it draws, so a script, embedded HTML, an animation or a reference to the network cannot survive the round trip, with no allowlist of this crate to keep; it also resolves the styles and draws text as outlines, so that a reader needs no CSS and no fonts. `usvg` writes the points of a path as absolute coordinates with the noise of `f32` (`985.80994`): 775 vector pictures of 300 books of Standard Ebooks were 47% larger than their sources compressed with zstd. The path data is therefore written again with relative coordinates (next row); shared styles and `use` still become attributes and copies, which OpenZL takes back. A raster picture inside a drawing would be a second picture format inside the first, so such a drawing stays AVIF. |
| Path data of a vector picture | Written again after `usvg` with relative coordinates and `h`, `v` and implicit commands, rounded to the largest power of ten that is at most a 200,000th of the largest coordinate of the path, between 1 and 10⁻⁸; each offset taken from the rounded point before it | As `usvg` writes it; `usvg` with fewer decimals; one number of decimals for every drawing; a step from the size of the document; SVGO's full `convertPathData` (`s`, `t`, arcs, absolute where shorter) | On four illustrations by Tenniel and the title page of *Through the Looking-Glass* the drawings are 17% smaller than their sources compressed with zstd at level 6, instead of 46% larger, and drawn at twice their size no channel of a pixel differs from the source by more than 16 of 255. Fewer decimals in `usvg` change almost nothing: the weight is in the absolute notation. A step from the coordinates of the path itself needs no knowledge of the transforms above it, scales with a drawing of any size, and stays well above the noise of `f32`, about a 8,000,000th of the coordinate, so that noise is rounded away; one number of decimals breaks a drawing of a unit square. Curves written as `s` or `t` would save little on the traced drawings of books, whose paths are lines. |
| SVG pictures drawn as AVIF | Drawn by `resvg` one pixel to a unit of the size the document declares, smaller above `max_picture_pixels`, and encoded as AVIF like any other picture | Leaving them out, the behaviour before AVIF drawing; a size of their own for the longer side | Before vector pictures, RFC 0001 stored pictures as AVIF only. Every book of Standard Ebooks has its cover, title page and logo as SVG, and the cover is a JPEG written into one: left out, 8,110 pictures were lost in 1,551 books. The declared size is what the author drew for; the cost is `resvg` in the `epub` and `html` builds, and text drawn with the fonts of the system that converts. |
| SVG pictures outside a conversion | `StoredPicture::from_svg`, public, used by the editor and the agents of `mbook-ui` | A copy of the rule in `mbook-ui`; the API of this crate kept as it was, as for the raster pictures of the editor | Asked for by the format author on 2026-12-11, as an exception to keeping the API unchanged for the editor. What makes a drawing static is a rule of the format that this crate applies to EPUB and HTML; a second copy would drift from it. The enum is not `#[non_exhaustive]`: it has one variant for each picture format of RFC 0001, and a new format changes what a caller must do with it. |
| Parsing the Markdown of a chapter | `pulldown-cmark` 0.13; `markdown` 1.0.0 for a text with a second definition of a label, a label with an escape, an entity or a line break, a bare `xmpp:` address, or blocks that run into each other where the two read it differently. Both fill one structure of blocks, definitions, links, pictures and raw HTML with their places | `markdown` for every text, the earlier behaviour; `pulldown-cmark` for every text; `comrak` | Measured on an EPUB with 1.46 MB of HTML and 1.22 MB of Markdown in 15 chapters, on an Apple M-series processor: `markdown` needs 36 ms to parse the book once and `pulldown-cmark` under 1 ms, and a conversion parsed the book nine times, which was 83% of its time. With the cache of `mbook` (below) and the two parsers it went from 420 ms to 131 ms on one core; the files are the same, byte for byte, on the six test books. `pulldown-cmark` alone is not enough: it keeps no second definition of a label and has no extended autolinks, both of which the dialect has. `comrak` reports lines and columns, not bytes. `mbook` and the reader keep `markdown`, so the format does not change. |
| Sections on all cores | Behind the `rayon` feature, like the pictures: the spine items of an EPUB, cleaning and cutting the sections, naming the headings of every chapter in a `Book` of its own, and parsing the chapters; the final text is given to `mbook` one chapter after another | Always in parallel; a call of `mbook` that takes the texts of many chapters at once | One feature decides whether the converter uses more than one core. Naming the headings needs `mbook`, and a chapter alone in a book is named as in the whole book, so no call has to be added to `mbook`. Measured on the same EPUB: 131 ms to 72 ms. The final `set_text` is half of what is left, because `mbook` has no way to prepare a chapter apart from its book. |
| Tables written from HTML | Cells as they are, `\| a \| b \|`, with `\| - \|` in the delimiter row | Every cell padded to the width of its column, the default of `htmd` and the earlier behaviour | Padding repeats spaces on every row of a column: plays of Standard Ebooks set as tables grew from 152 MB of Markdown to 371 MB, and one chapter of *The Birds* to 5.1 MB with lines of 7,000 characters. A reader parses the table either way. |
| Export feature | One opt-in feature for all writers | An export switch for each format or writing enabled by default | One dependency setting enables every output while the import-only build keeps its dependency set and minimum Rust version. |
| Export picture decoding | `avif-decode` 3 on rav1d | `image` with `avif-native` or `avif-decode` 1 with libaom | The feature shares the decoder with the application. `avif-native` links to system dav1d, and the older decoder builds libaom with CMake. |
| Diagrams and formulas in an export | Drawn as SVG and written as PNG pictures | Their alternative text, the earlier behaviour; SVG pictures; Mermaid fences and `$…$` in Markdown | Decided by the format author on 2026-11-22: figures go out as pictures. FictionBook and many Word and EPUB readers show no SVG, and an SVG diagram depends on the fonts of the reader for its labels; PNG looks the same everywhere. |
| Diagrams and formulas written in Markdown | `inline::extract` says what the text becomes and which resources it needs; the caller adds them | Changing the `Book` itself; moving every `$…$` of a text | Decided with the format author on 2026-11-27 for the text agents write: figures written as fences and dollars go into resources at once. A plan the caller applies lets it draw every figure first and refuse the whole change, and keeps a failed change from leaving resources behind. A `$` is plain text in mbook, so only the ranges the caller names as new are read: a price that a chapter already held does not become a formula. The alternative text comes from a leading `%% alt:` of a diagram, which stays valid Mermaid; a formula has none and its source stands in. |
| Where figures are drawn | The public `figure` module of this crate, used by export and by `mbook-ui` | A private copy for export beside the one of `mbook-ui`; a crate of its own | Decided by the format author on 2026-11-22. One renderer, so an export looks like the reader; the cost is four public items under `export`. A crate of its own would be published and versioned for two users. |
| A figure that cannot be drawn | Its alternative text, and the export goes on | An export error | RFC 0001 lets a reader show the alternative text; a book with one broken formula is still worth exporting. A picture that cannot be decoded still fails the export, as before. |
| The size of a figure in an export | Scaled to the body text of the output, drawn at two pixels per unit | The pixels of the drawing as they are | A formula drawn for 20-pixel text would stand out of a 16-pixel line, and a single pixel per unit blurs on a dense screen. |

## Prior art

| Tool | Taken from it | Left behind |
| --- | --- | --- |
| Calibre `ebook-convert` | Input plugins that produce one intermediate book; one output stage | An intermediate of XHTML and CSS |
| Pandoc | Readers, one document model, writers | A model that covers every construct of every format |
| `unpdf`, `undoc`, MarkItDown | Markdown as the result of extraction; pictures as separate resources | Raw HTML as a fallback |
| `mbook` | `open`-like entry points, `Limits`, non-exhaustive options and errors | |

## Settled and open questions

The questions of the first draft were settled by the format author on
2026-11-21; see [What is settled](#what-is-settled). Two were settled by the
implementation:

| Question | Outcome |
| --- | --- |
| Which crate writes Markdown for FB2 and text? | None: escaping is a function of this crate, tested against `markdown` 1.0.0 ([Dependencies](#dependencies)). |
| How does this crate keep its `markdown` configuration equal to that of `mbook`? | Both call `markdown::ParseOptions::gfm()`, and every converted book passes `Book::check`, which parses each chapter with the configuration of `mbook`. |

Still *proposed*: the names of the public items, and every front-end crate
marked so in [Formats and features](api.md#formats-and-features).

## Future possibilities

- **Conversion in bounded memory**: a writer in `mbook` that spools
  encoded resources to a temporary file and writes the tables last, fed by
  front ends that emit sections as they parse.
- **Progress and cancellation**, for the minutes a large comic takes.
- **A caller-supplied picture encoder**, for hardware or C encoders.
- **More formats** when a suitable crate exists: Mobipocket and KF8/AZW3
  (announced for `rbook`, which already reads EPUB here), DjVu, RTF, CBR.
- **JPEG 2000 pictures**, decoded before encoding.
- **A strict mode** that turns chosen warnings into errors.
- **Metadata from the front matter of a Markdown document**, and pictures
  given to a Markdown or HTML document as `data:` addresses or by a caller.
- **A command-line tool** on top of this crate and `mbook`.
