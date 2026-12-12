# Changelog

## [v0.4.3](https://github.com/M-Compressors/mbook/releases/tag/v0.4.3) - 2026-12-12

### Fixed

- `mbook-ui`: a page turned forward on a phone shows what follows the page
  left, and the next page can be reached. The fix of 0.4.2 covered rows
  seen of a table, but the height of the window still changed as a page was
  turned, and pictures are fitted to that height: the chapter was then
  divided again at the new height, and the reader put on the page that held
  their place, which started up to a page earlier, so a turn moved the text
  by a few lines. The pages are now divided around the start of the page
  shown, which stays whatever is learnt after: rows seen, another height of
  the window, a picture fitted to it. The pages after it follow on from it,
  and those before it are divided back from it, so that only the first
  page of a chapter is shorter. A start that fell inside a row of a table
  moves to the top of that row once it is seen. The rows seen of a block
  are kept while its own height stays.

## [v0.4.2](https://github.com/M-Compressors/mbook/releases/tag/v0.4.2) - 2026-12-11

### Documentation

- RFC 0001 gains the informative section "The Standard Ebooks catalogue":
  the sizes of all 1,552 books of Standard Ebooks as EPUB and as mbook,
  divided into text, vector pictures and pictures, with the size of every
  book in `measurements/standard-ebooks.tsv` on the site. Text is 26%
  smaller, and whole files of a sample of 301 books half the size. The
  `README.md` of the repository and of `mbook-converter` quote it.

### Fixed

- `mbook-ui`: turning to a page that starts inside a table, a list or code
  no longer sends the reader back a page. When the height of
  the page changed as the page was turned, as on a phone, the rows of the
  block seen so far were forgotten; the page turned to then began at the top
  of the block, and once its rows were seen the page before reached into it
  and became the page shown, so the next page could not be reached. The rows
  seen are now kept while only the height of the page changes, and rows seen
  on a page whose start stays move neither it nor the pages before it.

## [v0.4.1](https://github.com/M-Compressors/mbook/releases/tag/v0.4.1) - 2026-12-11

### Added

- `mbook-ui`: a right click on the text of the reader opens the menu of the
  system with **Copy**, **Copy link** over a web link, **Find in book**,
  **Share…** and **Select all**, and a right click in Visual opens one with
  **Cut**, **Copy**, **Paste**, **Bold**, **Italic**, **Link** and **Select
  all**.
- `mbook-ui` on Android: a long press in the reader shows the floating text
  toolbar of Android with the same commands and the apps that take selected
  text, in place of the edit menu GPUI Kit draws. `MbookActivity` gains
  `showSelectionMenu`, `hideSelectionMenu` and `shareText`, and
  `mbook-android` exports the native method through which it reports a
  command. The manifest asks to see the apps that handle `PROCESS_TEXT`.

### Fixed

- `mbook-converter`: a vector picture is no longer larger than its source.
  `usvg` writes the points of a path as absolute coordinates with the noise
  of `f32` (`985.80994`), and 775 vector pictures of 300 books of Standard
  Ebooks came out 47% larger than their sources, compressed; with
  *Through the Looking-Glass* the book was 35.8 MB against an EPUB of
  24.9 MB. The data of every path is now written again with relative
  coordinates, rounded to a 200,000th of the largest coordinate of the path
  without adding up errors: the illustrations of that book are 17% smaller
  than their sources, compressed, and look the same. `mbook-converter`
  depends on `svgtypes`, which `usvg` already uses.
- `mbook-ui` on Android no longer panics at start. GPUI Kit 0.13 resolves a
  monospace family as it starts, and GPUI panics when no family of its
  fallback list is installed; on Android only the bundled Noto Sans is one,
  and it was registered after the Kit. The fonts are now registered first.
- `mbook-ui` on Android draws its window again instead of a black screen:
  gpui-mobile is now commit `499dd2c` of the fork Mnwa/gpui-mobile. GPUI
  0.3.16 opens a window from a task of the main thread, and gpui-mobile ran
  those tasks holding the lock that opening a window takes, so the first
  window never opened.

### Changed

- `WriteOptions::default()` compresses tables and text at level 16 instead
  of the default of mopenzl, 6; `level: None` still leaves it to mopenzl.
  The text part of the measured book is 6.9% smaller (12.7% for its Russian
  edition), writing it takes about 50 ms instead of 6 ms, and decoding is at
  most 7% slower. The converter and the application write at level 16 too.
- The written bytes changed: `tests/fixtures/example.mbook` and
  `tests/fixtures/example-blocks.mbook` were regenerated.
- The measurements in the `README.md` and RFC 0001 were repeated with
  `mbook-converter` 0.4.0: the measured book is 1,581,021 bytes, its text
  part 198,883 bytes.

## [v0.4.0](https://github.com/M-Compressors/mbook/releases/tag/v0.4.0) - 2026-12-11

### Added

- Text blocks (format 1.0 draft, [ADR-0012](https://m-compressors.github.io/mbook/rfcs/adr/0012-text-blocks.html)):
  consecutive chapters, and the diagrams, formulas and vector pictures, may
  share one frame as a resource of kind 7, and the `resources` table gains an optional fifth
  column, `length`. A book of 2 KiB chapters becomes about a third smaller;
  books with large chapters, about 1% smaller. `BookReader` decodes the
  block of a chapter and keeps the last one, so reading in order decodes
  each block once.
- `WriteOptions::text_block_size`, 256 KiB by default; zero writes no text
  blocks. `ResourceKind::TextBlock` lists a block. The converter and the
  application write text blocks by default.
- A second fixture, `tests/fixtures/example-blocks.mbook`, the example book
  in text blocks. `tests/fixtures/example.mbook` is unchanged and is written
  with `text_block_size` zero.
- Vector pictures (format 1.0 draft, *proposed*,
  [ADR-0013](https://m-compressors.github.io/mbook/rfcs/adr/0013-vector-pictures.html)):
  an SVG document as a resource of kind 8, with its size in CSS pixels,
  shown with the picture syntax. An SVG document is text: a text block holds
  it as it holds a diagram, which the format author decided on 2026-12-11.
  A reader of an earlier draft skips one that has a frame of its own and
  shows the alternative text. The cover stays AVIF.
- `Book::add_svg(path, svg, size)` adds one; it is stored as given, after
  the formulas in their text blocks, and `mbook` gains no dependency.
  `Book::read` and `BookReader::load` refuse an SVG picture that is not
  UTF-8. `PictureFormat`,
  `Picture::format`, `PictureEntry::format` and `ResourceKind::VectorPicture`
  tell the two formats apart; `BookReader::cover` gives an AVIF picture only.
- The converter keeps the SVG pictures of EPUB and HTML as vector pictures,
  written back by `usvg` as static drawings: scripts, `foreignObject`,
  animation and outside references are left out, styles resolved and text
  drawn as outlines. A drawing with a raster picture inside, or the cover,
  is still drawn as AVIF. `PictureOptions::vectors`, on by default, turns
  this off. Export keeps them as SVG in EPUB, HTML and Markdown and draws
  them as PNG for the other formats.
- The application draws vector pictures in the reader, the editor and for
  agents at the size they are shown. It reads no file and draws no raster
  picture that a drawing names in an `image` element.
- `mbook_converter::StoredPicture`, with `from_svg`, makes a picture of a
  book from an SVG document by the rule of the converter: a static vector
  picture, or AVIF when the document holds a raster picture or vectors are
  off.
- The editor adds SVG files, chosen or dropped on a chapter, as vector
  pictures named `.svg`; their dialog asks only for the name. A drawing that
  holds a raster picture is drawn as AVIF and named `.avif`, and so is one
  chosen for the cover. `add_picture` of the MCP server keeps an SVG
  document as a vector picture as well, instead of drawing it.

### Changed

- CI draws the screens of `mbook-ui` in a job of its own on macOS, with the
  new profile `screens` of the workspace, which optimises the dependencies:
  the visual test took 45 minutes on a macOS runner, and on an Apple M5 Pro
  takes 35 s instead of 222 s. The other test
  jobs skip it with `MBOOK_VISUAL_SKIP`. The visual test lists the fonts
  of the system once instead of once per picture.
- A conversion is about six times faster on text: an EPUB with 1.46 MB of
  HTML took 420 ms and takes 72 ms with the `rayon` feature, 131 ms without
  it, and the files are the same, byte for byte. The converter reads chapters with
  `pulldown-cmark` and keeps `markdown` for the texts it cannot be trusted
  with; `mbook` and the format keep `markdown`.
- `Book::check` and `Book::write` no longer parse a chapter whose text has
  not changed: a chapter keeps the analysis made when its text was stored.
- The `rayon` feature of the converter also reads the sections of every
  format on all cores, not only the pictures.
- `ProblemKind::MissingCover` also reports a `cover` that names a vector
  picture; its message is now "the cover is not an AVIF picture of the
  book". A converted book names its SVG drawings `img/NNNN.svg`.
- Files written with the default options are not read by mbook 0.3.10 and
  earlier, which reject a `resources` table with more rows than the
  container has records. Write with `text_block_size` zero for them.

- The reader shows a page at a time only; the scrolling layout and the
  **Read one page at a time** setting are gone. Every way of moving turns one
  page: a tap or a click at an edge, a swipe, a notch of the wheel, the keys
  and the footer buttons. A sideways swipe no longer jumps to another
  chapter; past the last page the next chapter opens, and Command+[ and
  Command+], the contents and the slider still go to another chapter. A
  stored scrolling layout opens in pages.
- **Page-turn animation** lifts the page off as a leaf of paper, over the
  next one, with its shadow on the edge, and lays the page before it down
  again from the left; it no longer fades one page out before the next
  slides in. Turning into a neighbouring chapter is a turn too; a jump by
  the contents, a link or the slider fades one page into the other. A
  turn waits until the page turned to is laid out, so it never shows half
  made.

### Fixed

- `mbook-converter`: a `!` right before a link with an `id` in HTML or
  EPUB, as in `…ensuit!<a id="noteref-14" href="endnotes.xhtml#note-14">14</a>`,
  is written as `\!`. It made the link a picture, which was dropped with
  `PictureDropped`, and the `!` and the note reference were lost from the
  text: 406 places in 123 books of Standard Ebooks.
- `mbook-converter`: SVG pictures of EPUB and HTML are drawn with `resvg`
  at the size they declare and stored as AVIF; they were dropped with
  `PictureDropped`. Every book of Standard Ebooks lost its cover, title page
  and logo. An SVG document draws a PNG, JPEG, GIF or WebP written into it
  as a `data:` address, within `max_picture_pixels`, and never reads a file
  it names by its path; the figures of an export follow the same rule.
- `mbook-converter`: the cells of a table converted from HTML or EPUB are
  no longer padded with spaces to the width of their column. A play set as
  a table had chapters of several megabytes, almost all spaces. The written
  Markdown of every table changes.
- A page of the reader no longer cuts through a line of a list, a table,
  code or a quotation, nor through a picture or a formula that stands among
  words: such a block ends a page between the rows the Kit drew, found from
  its hit testing. A list or a table that does not fit under the text before
  it fills the rest of that page instead of leaving it blank. A picture,
  diagram or formula alone in its paragraph is still never divided.

## [v0.3.10](https://github.com/M-Compressors/mbook/releases/tag/v0.3.10) - 2026-12-08

### Changed

- `mbook-converter`: the EPUB export is written by `rbook`, which already
  reads EPUB, instead of `epub-builder`. `epub-builder` 0.8 needs `zip` 6,
  which is under five security advisories; the export only wrote archives
  and did not reach the affected code, but the vulnerable version is gone
  from the tree. The landmarks no longer need a second pass over the
  archive. The written bytes change: the navigation document is
  `OEBPS/toc.xhtml`; the contents are the entries of the book nested by
  their levels, without an entry per chapter that repeated the title of its
  first entry, and with a chapter that no entry leads to listed as
  `Chapter` and its number; the cover page is no longer an entry of the
  contents; the NCX is titled with the book; every landmark is in the guide,
  one that EPUB 2 has no type for as `other.` and its type of EPUB 3, and
  the guide no longer lists the contents; the package carries the date of
  the book as `dc:date`, or the time of the export when it has none; and
  `META-INF/com.apple.ibooks.display-options.xml` is no longer written.
- `mbook-ui` moves to GPUI Kit 0.13 (gpui-pre 0.3.16, GPUI Fast 0.1.22) and
  `gpui-kit-markdown-editor` 0.6, with their default features off: a desktop
  build no longer compiles upstream GPUI or syntect. On Android it takes the
  commit `9661dbb` of the fork Mnwa/gpui-mobile, on gpui-pre 0.3.16.
- The reader draws footnotes as GitHub does, with GPUI Kit's own footnotes:
  a raised number at each reference, and the referenced footnotes numbered
  in a list after the text, each with a `↩` link back. A click on a
  reference still goes to its footnote, on its page in paged mode, and
  Escape or **Return to previous passage** still comes back.
- In the settings, the page tones are one stop of Tab; the arrow keys move
  between them and choose the one they reach.
- Remove commands in the library and the editor menus are drawn as
  destructive.
- `mbook-converter`: `merman` 0.12, with its `layout-dagre` feature for
  flowcharts, still without ELK; `undoc` 0.31; `unpdf` 0.57.

### Fixed

- `mbook-ui`: the accessibility tests pass on Windows again. GPUI Kit 0.13
  renamed the element of a window button from `ControlIcon` to
  `WindowControl`, and the tests still left only the old name out of their
  checks.
- `mbook-ui`: the Windows executable starts again. GPUI Kit 0.13 no longer
  lets GPUI embed its manifest, and without one Windows loads the old
  Common Controls, which lack the `TaskDialogIndirect` GPUI imports, and
  refuses to start the process (`STATUS_ENTRYPOINT_NOT_FOUND`). `build.rs`
  now compiles a manifest of the package into every Windows binary with the
  icon: Common Controls 6, awareness of the DPI of each monitor, Windows 10
  and later.

## [v0.3.9](https://github.com/M-Compressors/mbook/releases/tag/v0.3.9) - 2026-11-27

### Added

- The application serves the Model Context Protocol to agents on this
  computer, such as Claude Code, Cursor and Codex, once **Serve MCP to agents
  on this computer** is turned on in the settings. It listens on
  `127.0.0.1:7341`, or the next free port, over Streamable HTTP, needs no
  token, and refuses a request with an `Origin` or for another `Host`, so
  that no web page can reach it. Its
  28 tools list, create, import, export and delete books; read a book's
  structure, chapters by section or by lines, figures and pictures, the
  latter as PNG; add, edit, write, move and remove chapters; add pictures
  from a file, base64 or SVG; add and change diagrams and formulas, drawn
  first; set the metadata, contents and landmarks; check, save and discard;
  and open a book in the window. Removals, discarding and overwriting a file
  are confirmed in a dialog, and so are reading a book or a picture from a
  file of the computer and writing a file; the dialog can allow a kind of
  action for the rest of the session of a client. The skill `mbook-authoring` tells an agent how
  to write a book: as a skill of MCP, as resources, through `get_guide` and
  in the instructions of the server; three prompts start common tasks.
- An agent and the editor share one session of a book: the editor shows the
  changes of an agent as they are made, an agent cannot change a chapter
  while text typed into it has not been sent, and text typed over a change
  of an agent is kept as a draft. A badge shows while an agent is at work,
  and closing the window over changes an agent did not save asks first.
- `mbook-converter`: `inline::extract` moves the Mermaid fences and the
  `$…$` and `$$…$$` of a Markdown text into diagram and formula resources,
  only within the ranges a caller names as new, with the alternative text
  and caption of a diagram from `%% alt:` and `%% caption:`.
- `mbook-converter`: `Figure::png` draws a diagram or a formula as PNG, and
  `FigureError::Raster` says when a drawing has no size.

### Changed

- `resvg` is a dependency of the workspace, shared by `mbook-converter` and
  `mbook-ui`.

## [v0.3.8](https://github.com/M-Compressors/mbook/releases/tag/v0.3.8) - 2026-11-27

### Added

- Visual draws the pictures of the chapter in the text instead of a
  placeholder, decoded at the width of the text and no larger than they
  are. While one is decoded its place is kept at its size, so the text does
  not move when it appears. Only pictures of the book are shown.
- Visual draws the diagrams and formulas of the chapter as Preview does, at
  the size of the text and in the colours of the page; a formula alone in
  its paragraph is a display formula.
- A Word document's paragraphs in a style of code (`Source Code`, or
  `HTML Preformatted` or `Code` in a monospaced face) are imported as one
  fenced code block with their text as written, instead of one escaped
  paragraph per line; in a table cell each is a code span. This comes with
  `undoc` 0.29, which also no longer panics on a part that begins with more
  than one byte-order mark.

### Changed

- The interface is built with GPUI Kit 0.11 (GPUI Fast 0.1.19 on the
  desktop, gpui-pre 0.3.14 on Android) and its Markdown editor 0.4.1. On
  Android, gpui-mobile is pinned to a commit of the fork Mnwa/gpui-mobile
  that moves it to gpui-pre 0.3.14, instead of a commit of
  longbridge/gpui-mobile#56.
- On Windows, the book formats are registered with `windows-registry`
  0.100 instead of 0.6. GPUI still brings 0.6, so both are built.

### Security

- On Android, mbook no longer opens a document that another app hands over
  as a URI of mbook itself: a `content:` URI of its own provider, or a
  `file:` URI inside its private storage. Any app may start the activity
  that receives documents, and mbook read such a URI with its own
  permissions, so an app could have it copy and open a file of mbook that
  the app cannot read. The URI is refused and logged.

## [v0.3.7](https://github.com/M-Compressors/mbook/releases/tag/v0.3.7) - 2026-11-24

### Changed

- The dialog that makes or edits a diagram or a formula takes most of the
  window instead of 570 pixels. In a wide window the drawing stands beside
  the source, and the source field grows with the window instead of staying
  120 pixels high. The preview fits the drawing into the space it has,
  instead of 180 pixels of height, and enlarges a small one up to twice its
  size; **Actual size** shows a large one at its size in the text, scrolling.
  A diagram or a formula that is edited is drawn as its dialog opens.

## [v0.3.6](https://github.com/M-Compressors/mbook/releases/tag/v0.3.6) - 2026-11-24

### Added

- The application speaks Russian as well as English. At start it takes the
  first language of the system it is translated into, and English when the
  system prefers none of them; the settings have a Language choice
  (System language, English, Русский), which applies at once, the menu bar
  of macOS included. Counts take the Russian plural forms ("1 книга",
  "3 книги", "5 книг"). The controls of GPUI Component follow the same
  language. The visual test draws the screens in Russian with
  `MBOOK_VISUAL_LANGUAGE=ru`.

### Fixed

- The editor says "1 byte" for a file of one byte, not "1 bytes".
- The bar of a page keeps its actions inside a narrow window: a long title
  is cut short instead of pushing them off. On a phone, **Save** of the
  editor stood partly outside the window.

- On Android, **Copy** and **Cut** put the text on the clipboard of the
  system, and **Paste** takes what another app copied. They used to keep the
  text inside the application, so copying a selection of the reader and
  pasting it elsewhere pasted nothing. The APK packs the clipboard class of
  gpui-mobile.

## [v0.3.5](https://github.com/M-Compressors/mbook/releases/tag/v0.3.5) - 2026-11-24

### Added

- `mbook-converter`: the opt-in `rayon` feature encodes the pictures of a
  source on all cores at once, in runs of at most 32 megapixels, instead of
  one after another. The book is the same, byte for byte. The application
  enables it: on eight threads an EPUB of 45 pictures was converted in 2.6 s
  instead of 3.9 s.
- `mbook-converter`: an exported EPUB lists the landmarks of the book. They
  go into its `landmarks` navigation, with their anchors, and those with an
  EPUB 2 type into the guide. `about-the-author`, private kinds and
  landmarks that lead nowhere are left out, and a landmark without a title
  is given the name of its kind.
- `mbook-converter`: an exported Word document numbers the items of its
  lists with the numbering of Word, indented by level, and starts a
  numbered list at the number of its first item, so that the document is
  read back with the same lists. The items used to be paragraphs with the
  marker as text.

### Changed

- The application computes on a pool of `rayon` with half the threads of
  the system and a stack of 16 MiB per thread: preparing chapters, decoding
  and encoding pictures, drawing figures, converting, exporting, searching,
  filtering the library and every change of a book being edited. The
  background executor of GPUI awaits that work and keeps reading and writing
  files, the catalogue and the network. An import converts on half the
  cores.
- The application encodes pictures with the NEON assembly of `rav1e` on
  ARM: Android, and the Mac with Apple silicon. Importing a book with many
  pictures takes about half as long; on x86 the encoder stays pure Rust.
- The APK holds only the Java classes of gpui-mobile that mbook uses, and
  building it prints no warnings: javac no longer notes the deprecated APIs
  of gpui-mobile's camera, location and microphone classes, and apksigner
  is given native access on a JDK 24 or newer. mbook's own Java is compiled
  with every warning as an error.

### Fixed

- `mbook-converter`: a Word item nested under a numbered item is imported
  inside it. It used to join the list of its parent, and a bulleted item
  under a number split that list in three: `undoc` indents a level by two
  spaces, which CommonMark reads as nested under a bullet only.
- `mbook-converter`: an item of a list and the list nested in it are
  exported to DOCX, FictionBook and plain text as separate paragraphs. A
  tight nested list used to run into the paragraph of its parent item, as
  in `• Pear• Green pear`. Plain text indents a nested item by two spaces.
- An EPUB exported from a book without a cover no longer has an empty
  `landmarks` navigation, which EPUB does not allow.
- Scrolled to the end of a chapter, the last lines of a scrolling text no
  longer lie under the controls at the bottom of the reader: the text is
  followed by room as tall as them, so its end stops above them.

## [v0.3.4](https://github.com/M-Compressors/mbook/releases/tag/v0.3.4) - 2026-11-23

### Fixed

- On Android, a book opened with mbook from another app, such as Telegram,
  was imported, but mbook did not come up. A second activity started in the
  task of that app closed at once; a windowless activity now receives the
  document and brings mbook up. The process now ends with the activity, so
  that a later start is a fresh one.

## [v0.3.3](https://github.com/M-Compressors/mbook/releases/tag/v0.3.3) - 2026-11-23

### Added

- The application runs on Android. `crates/mbook-android` is its shell, and
  `crates/mbook-android/android.sh` builds an APK for arm64 with the tools of
  the Android SDK. The release workflow builds and signs one for each
  release, as `mbook-vX.Y.Z-android-arm64.apk`; continuous integration lints
  the Android build and keeps a debug-signed APK of every run. On Android
  the interface runs on gpui-pre with the platform of gpui-mobile, pinned to
  a commit of longbridge/gpui-mobile#56; the desktop stays on GPUI Fast.
- On Android, books and pictures are chosen with the document picker of the
  system, and **Export** sends the converted file to the share sheet, from
  which it can be saved to a folder. **Share** works as on the desktop.

- The reader goes to the next chapter with a swipe to the left over a
  scrolling text, and to the previous one with a swipe to the right, with a
  finger or two on a trackpad.
- An announcement is dismissed with a tap or a sideways swipe, since a touch
  screen never shows its close button.
- The application registers itself for the book formats it reads. Finder,
  Explorer and the file managers and apps of Android offer it for an mbook
  file, which it owns, and under **Open with** for EPUB, FB2, PDF, comic
  archives, Word, HTML, Markdown and text. A file opened with it, or named on
  its command line, is added to the library, and one file opens its book.
  macOS reads the formats from the bundle, Android from the manifest, and on
  Windows the application writes them to the registry of the current user
  when it starts.

### Changed

- Views keep clear of the system bars that gpui-mobile measures on Android,
  in addition to the insets GPUI reports. On Android the bar at the top of a
  page has no window buttons.
- A scrolling text runs to the bottom of the reader, under a footer that
  stays; the text fades into the page behind its buttons and status. A paged text
  keeps the room of its footer. Hidden controls come back when the text is
  scrolled back and at the end of a chapter.
- `mbook_ui::run` takes the files to open as a third argument.
- In a compact window, the editor's list of sections and chapters opens as a
  sheet from a menu button beside Back, and Back leaves the editor. Back used
  to open the list first.
- Notifications are as wide as the window allows, up to their own width, and
  start below the system bars of a phone.

### Fixed

- A Linux build of `mbook-ui` with its default features compiled with a
  warning about an unused variant of the updater; continuous integration now
  lints that build.
- On Android, **Share** and **Export** showed no share sheet. They now go
  through the activity of `mbook-android`, which lends the file with a
  read-only content provider and no longer leaves a copy in
  `Download/Robius Share/`.
- A tap or a sideways swipe on a notification over the reader turned the
  page or changed the chapter as well.
- On Android, **Show the file** in the book menu did nothing; it is left
  out there, since no file manager can see the library of the application.

## [v0.3.2](https://github.com/M-Compressors/mbook/releases/tag/v0.3.2) - 2026-11-23

### Added

- The book menu of the library has **Share**. It opens the share sheet of
  the system with the mbook file of the book, named after its title, so it
  can be sent through AirDrop, Messages, Mail, a messenger or a social
  network. It uses the `robius-share` crate.
- The reader uses the landmarks of a book. A book read for the first time
  opens at its `start` landmark instead of at its first page. The contents
  panel lists the landmarks under **Go to**, above the entries, and choosing
  one goes there; Escape comes back.

### Changed

- The editor's Landmarks section handles every kind of landmark, not only
  `notes`. It opens with what landmarks give a reader. Where the text
  begins has a block of its own that says whether it is marked. The other
  places are listed by the name a reader is shown, and **Add a landmark…**
  chooses the kind from a menu grouped by what a reader looks for, with a
  line that says what the choice gives. A new landmark is put in the order
  of the book.

## [v0.3.1](https://github.com/M-Compressors/mbook/releases/tag/v0.3.1) - 2026-11-23

### Added

- The reader opens a picture, a diagram or a formula that stands alone in
  its paragraph over the whole window when it is clicked or tapped. The
  viewer fits it to the window and zooms it with buttons, `+`, `-` and `0`,
  a pinch, or the wheel with Command or Control held; an enlarged picture
  is moved by dragging or scrolling. A picture is decoded again at its own
  size for the viewer.
- `mbook_converter::figure`, with the `export` feature, draws a Mermaid
  diagram or a KaTeX formula as SVG with its size and baseline, in the
  colours of a page. `mbook-ui` draws the figures of its pages with it; the
  renderer moved there from the application.

### Changed

- The documentation is one site with two kinds of document. RFC 0001 and
  its decision records specify the format and nothing else. RFC 0002,
  RFC 0003 and RFC 0004 are retired: what they said about `mbook`,
  `mbook-converter` and `mbook-ui` is now a section of pages per crate,
  with an overview, a guide, reference pages and the design. The pages of a
  crate describe the code and are not normative.
- The book moved from `rfcs/` to `docs/`, with the format under
  `docs/src/rfcs/`, and is built with `mdbook build docs`. The addresses the
  site had before lead to the new pages.
- The README of each crate holds more examples and a summary of its pages:
  the two types, limits and features of `mbook`; the formats, the losses a
  conversion reports and the defaults of `mbook-converter`; the screens,
  keys and storage of `mbook-ui`.
- The site shows the icon of the application, links every page to its
  source for editing, and gives tables the width of the column.

### Fixed

- Export writes the diagrams and formulas of a book as PNG pictures in
  EPUB, DOCX, FictionBook, PDF, comic archives, HTML and Markdown instead
  of their alternative text. A formula alone in its paragraph is a display
  formula, one inside a line sits on the baseline of the line in EPUB, HTML
  and Markdown, and a figure that cannot be drawn is still written as its
  alternative text.
- The reading example of the README compiles: it kept the iterator of
  chapters borrowed while it read a chapter.
- The pages of `mbook-ui` no longer list conversion from mbook among the
  non-goals, nor export among the future possibilities: the application
  exports since v0.3.0.

## [v0.3.0](https://github.com/M-Compressors/mbook/releases/tag/v0.3.0) - 2026-11-23

- Export a saved book from the library’s book menu as EPUB, DOCX, PDF, FB2,
  CBZ, HTML, Markdown or plain text.
- `mbook-converter` exposes `Converter::export` for an existing `Book` and
  `Format::extension` for suggesting an output file name, both behind the
  optional `export` feature. The application enables that feature.

- Paged reading keeps the final page aligned with its starting block, so a
  short final page shows the whole illustration without carrying over a
  strip of the preceding page.

- The reader defaults to scrolling, with optional pagination, five page tones,
  bundled Literata and Noto Sans, and locally saved controls for enlarged text,
  column width, paragraph spacing, motion and reading progress. It keeps the
  saved chapter and source position when appearance changes or is reset.
- Find highlights the current match when the Markdown renderer can map its
  source span. Closing Find returns to the passage where it opened. Footnote
  references open their definitions and offer a return to the prior passage.

- The reader searches all chapters of the book, and the editor searches the
  current chapter including unsaved edits. Open search with the magnifying
  glass, Command+F on macOS or Control+F on Windows and Linux.
- The release workflow publishes `mbook` and `mbook-converter` to crates.io
  through Trusted Publishing before building the application installers.
- A manual release run uses the selected Git tag as its ref.
- The update banner sits below the title bar, keeping macOS window controls,
  the update message, and the update buttons clear of one another.

## [v0.2.0](https://github.com/M-Compressors/mbook/releases/tag/v0.2.0) - 2026-11-23

### Added

- Format 1.0 stores diagrams and formulas as Mermaid and KaTeX source.
  Chapters refer to them using Markdown image syntax, with alternative text
  for readers that cannot render them. `mbook` reads, writes and edits both
  resource kinds.
- The reader and chapter Preview render diagrams and formulas locally. A
  formula alone in a paragraph is set as a display formula. A formula in
  running text sits on the baseline.
- The editor has **Diagrams** and **Formulas** sections with source editing,
  Mermaid and LaTeX syntax highlighting, preview and removal. The Visual
  toolbar inserts existing resources at the caret. Leaving the alternative
  text field empty uses **Diagram** or **Formula** as the description.

- The book editor's Landmarks section can add, edit and remove `notes`
  landmarks with a chapter, an optional anchor and an optional title.
- The book editor has a Contents section. It shows the contents a reader is
  shown, says whether they follow the headings or are a list the book keeps,
  and opens the chapter of an entry.
- A contents list the book keeps is edited entry by entry in the Contents
  section: an entry gets another title or place, moves one level in or out
  with the entries under it, or is removed, and **Add an entry…** adds one.
  The editor keeps the list in the order of the book. Entries that lead
  nowhere or are out of order are marked, and one control sorts the list.
  The Problems section has **Open Contents** beside the control that
  rebuilds the contents.
- The entries of a contents list the book keeps follow their chapter: they
  move with it in the reading order, when the list was in the order of the
  book, keep leading to it when its file is renamed, and are removed with
  it. The question before a chapter is removed says how many entries go
  with it. Each of the three used to block the save.
- Landmarks follow their chapter in the same way: they keep leading to it
  when its file is renamed and are removed with it, and the question counts
  them.
- **Picture** in a chapter opens one dialog: choose a picture of the book by
  its thumbnail, or add one from a file, describe it, and it is put where
  the caret is. Picture files can also be dropped on a chapter.
- **Link** works without a selection: the dialog asks for the words too. A
  link can lead to a chapter or to a heading inside it, chosen by title, and
  is removed from the same dialog.

### Changed

- The editor lists chapters by number and title instead of by path, under
  the sections about the whole book. A compact window shows both in one
  list.
- **New chapter…** asks for a title, which becomes the first heading of the
  chapter, instead of a path.
- The views of a chapter are named in words. Moving, renaming and removing
  a chapter are in a menu at the end of the chapter bar.
- The Visual toolbar is one row. The control that removed a link is now in
  the link dialog.
- A notes landmark is given its place by choosing a chapter and a heading,
  not by typing an anchor name.

### Fixed

- Saving a book with an empty contents list builds it from chapter headings.
  The editor remembers the automatic mode when the book is reopened.

## [v0.1.0](https://github.com/M-Compressors/mbook/releases/tag/v0.1.0) - 2026-11-22

### Changed

- Open the first chapter in Visual when editing a book, including in
  compact windows.
- Update the native file-picker dependency to `rfd` 0.18 and use
  `similar` 3 for Markdown block comparisons.
- The reader shows a page number for the whole book and marks estimates
  while chapters are still unmeasured. A position slider previews the
  destination and seeks on release. The slider appears when the pointer
  reaches the bottom strip, while seeking, or when it has keyboard focus.
- The default reading text size is 20 px. Saved text sizes still apply.
- The mbook reader lays out chapters as individual pages, with an animated
  turn, a persistent page number, and progress that fades with the controls.
  The appearance panel uses page-tone swatches and icon steppers, and books
  fall back to installed serif fonts.
- The library gives cover art and reading status more space. The editor uses
  a segmented icon picker for its chapter views and draws its preview in the
  selected page tone.

- A dependency that only one crate uses is declared in that crate's own
  manifest; the manifest of the workspace keeps what several crates share.
- Continuous integration installs the libraries GPUI links on Linux, and
  checks the minimum Rust version of the libraries without `mbook-ui`,
  which declares its own.
- The library crate `mbook-core` is renamed `mbook`: the package, the
  folder `crates/mbook/`, the import path `mbook::` and RFC 0002
  (`0002-mbook-api.md`). `mbook-converter` re-exports it as
  `mbook_converter::mbook`.

### Fixed

- Install NASM for the x86 AVIF decoder in Linux CI and in the macOS and
  Windows x64 release builds.
- Compile the update installer only on platforms that use it, with its unit
  tests still available on Linux.
- Keep GPUI Kit's window buttons outside the headless accessibility
  assertions for application controls.
- Fit tall pictures within a reader page while keeping their proportions.
- Command+S is available through File > Save on macOS. Save includes
  pending edits in the Details form.
- Enter in Visual starts a new paragraph without showing Markdown's blank
  separator line.
- The native book, picture, and cover pickers filter to supported file
  extensions.

- The shelf hover highlight has padding around the cover and reading status.
- AVIF pictures decode on a dedicated stack, so opening an illustrated
  chapter works on macOS background queues.

### Added

- Offer a chapter picker in the Visual link dialog and a chapter picture
  preview in its toolbar. The Pictures section displays a thumbnail gallery. Picture
  and cover import offer quality and resolution controls before encoding.
- Visual uses `gpui-kit-markdown-editor` with editable GFM tables, nested
  lists and task items, link editing, picture insertion, and fenced code
  blocks with a language picker.
- A Visual chapter editor with formatting controls and undo and redo.
  Source and Split modes highlight Markdown syntax.
- **New book…** in the library creates a book and opens its empty first
  chapter in the Markdown editor.
- RFC 0004, the design of `mbook-ui`: a reading application with a library,
  a reader and an editor, built with GPUI Kit, usable without a pointer and
  with a screen reader.
- `mbook-ui`, a first version of the application of RFC 0004. The package
  requires Rust 1.100 and is not published to crates.io.
  - A library kept under the data directory of the platform, with a `redb`
    catalogue that is rebuilt from the books when it is lost or damaged.
  - Opening a file adds it: an mbook file is copied, a file in any format of
    `mbook-converter` is converted first. A book the library has is not
    added twice.
  - A reader that takes one chapter and the pictures on screen from the
    file, keeps the place a book was left at, and has page tones, a choice of
    typeface and size, and a table of contents.
  - An editor for the metadata, the cover, the chapters as Markdown with a
    preview, and the pictures; a picture that is not AVIF is encoded with the
    `image` crate.
  - Updates from the releases of this repository through `self_update`,
    verified against a key built into the application.
  - The Cargo feature `visual` and the test of the same name render every
    screen into `target/visual/` without a window.
- `.github/workflows/release.yml`: builds the installers of the application
  for a tag, signed, when a maintainer starts it. It has not been run.
- `mbook`: tests that count the bytes a reader takes from a large book. To
  open it takes less than a twentieth of the file; one chapter, less than
  two thirty-seconds.
- RFC 0001, the mbook file format, version 1.0, with seven decision records.
- RFC 0002, the API of `mbook`.
- RFC 0001 and ADR-0010: a book can list its notable places as *landmarks*,
  each with a kind from a fixed vocabulary (`start`, `glossary`, `index`,
  …), an optional title and a place named like the target of a link. They
  are stored in an optional table, a resource of the new `kind` 4 placed
  after the five fixed ones.
- `mbook`: `Book::landmarks` and `Book::set_landmarks` with the new
  `Landmark`, `BookReader::read_landmarks` with `LandmarkEntry`,
  `ResourceKind::Landmarks`, `Error::InvalidLandmark` and
  `ProblemKind::DanglingLandmark`. A book without landmarks is written to
  the same bytes as before.
- `mbook-converter`: the landmarks of an EPUB 3 book, and the guide of an
  EPUB 2 book, become the landmarks of the converted book.
- RFC 0003, the API of `mbook-converter`.
- `mbook-converter`, the crate of RFC 0003: `Converter` turns a book given as
  any `Read` or as a byte slice into an mbook file or into a `Book`.
  - Source formats, one Cargo feature each and all on by default: EPUB, FB2
    (plain or inside a ZIP), PDF (a scan becomes one picture per page), comic
    book archives, Word documents, HTML, Markdown and plain text. The format
    is detected from the content.
  - Pictures in JPEG, PNG, GIF, WebP and BMP are encoded as AVIF through the
    `image` crate; AVIF pictures are kept as they are.
  - Links inside a book keep their target down to the block, through anchor
    definitions; the contents of the source become the contents of the book.
  - Whatever cannot be kept is reported as a `Warning`.
- `mbook`, the library of RFC 0002:
  - `BookReader` opens a file from anything that can seek, checks its tables
    against RFC 0001, and decodes chapters and pictures on demand; it
    resolves link and picture destinations.
  - `Book` is the in-memory model: `Book::read` and `BookReader::load` build
    it from a file, `Book::new` from nothing; chapters and pictures are
    added, moved and removed by path.
  - `Book::check` reports every broken link, missing picture, piece of raw
    HTML and unresolved contents item; `Book::write` and `Book::save` refuse
    an invalid book, and `save` replaces a file atomically.
  - Anchors and the table of contents are computed from the headings, with
    names by GitHub's rule; picture sizes are read from the AVIF container.
- Workspace lints, CI, and the repository's policy documents.

- RFC 0001, ADR-0008 and ADR-0009: a chapter can name lines that are not
  headings, with an anchor definition in front of the line, `[fig-1]: #fig-1`.
  The names are stored in an anchor table of the chapter, a resource of the
  new `kind` 3 placed directly before it, and are reached by a link fragment
  like the anchor of a heading.
- `mbook`: a `Book` reads the anchor definitions of a chapter from its
  text, whenever the text is given or replaced, and shows them as
  `Chapter::extra_anchors`; `BookReader::read_extra_anchors` reads them from
  a file, and `BookReader::read_resolve` follows a link to one. A book
  without anchor definitions is written to the same bytes as before, so the
  checked-in example file is unchanged.

### Changed

- `mbook`: `BookReader::resolve` returns the new
  `Destination::ExtraAnchor` for a fragment that is not the anchor of a
  heading when the target chapter has an anchor table. `ResourceKind` has
  the variant `ChapterAnchors`, and `Error` the variant `Unresolved`.

- RFC 0001: a `toc` row with a non-zero offset must match an `anchors` row,
  so that a contents target can always be written as a link destination.
- RFC 0001: a heading whose anchor name would be empty gets no anchor row;
  and the part of a valid position that needs the text of a chapter is
  checked when that chapter is decoded.
