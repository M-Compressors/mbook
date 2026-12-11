# ADR-0013: Vector pictures are SVG documents in a resource kind of their own

**Status:** Proposed\
**Date:** 2026-12-11\
**Deciders:** Format author

## Context

A picture of a book is an AVIF file ([ADR-0002](0002-stored-avif.md)). That
suits a photograph, but many pictures of EPUB and HTML books are drawings:
maps, schemes, charts, logos, ornaments. A converter drew each one at a fixed
size and stored the pixels. A drawing stored that way:

- loses its edges when a reader shows it larger than it was drawn, on a
  tablet or with a larger text size;
- is often larger than the drawing itself: a scheme of a few kilobytes of
  SVG becomes tens of kilobytes of AVIF, with the artefacts of a lossy codec
  around every line;
- cannot be shown in the colours of a night page, which a diagram of
  [ADR-0011](0011-diagrams-and-formulas.md) can.

The format author asked for the drawings of a source to be kept as vectors,
in a resource kind of their own, within version 1.0. Two constraints shape
how:

- A chapter is GitHub Flavored Markdown without raw HTML, so that it carries
  no active content ([ADR-0006](0006-markdown-dialect.md)). SVG is XML that
  can hold scripts, embedded HTML, animation and references to the network.
- A reader that does not know a later addition must still show the book
  ([RFC 0001](../0001-mbook-format.md#versioning)).

## Decision

A book may carry *vector pictures*. Each is a resource of `kind` 8 whose
decoded content is an SVG document, and a chapter shows it with the picture
syntax, `![alt](img/map.svg)`, like an AVIF picture of `kind` 2. The
resource table gives both kinds a size, `width` and `height`, so that a
reader reserves the space of either before it decodes it.

A vector picture is meant to be a *static* drawing: what the
[SVG Integration](https://www.w3.org/TR/svg-integration/#secure-static-mode)
specification calls secure static mode, which browsers use for an SVG shown
by an `<img>` element. A writer should store nothing else, and a reader
draws whatever it finds that way: it runs no script, plays no animation and
fetches nothing.

The cover stays an AVIF picture.

## Options considered

| Dimension | A: SVG as a resource of a new kind | B: SVG under `kind` 2, told apart by its bytes | C: AVIF only, as before | D: a vector format of the format's own |
| --- | --- | --- | --- | --- |
| Reader complexity | An SVG renderer, optional: without one the alternative text is shown | The same renderer, and a sniffing rule for every picture | None beyond AVIF | A renderer written for the format; no library exists |
| File size | The drawing, compressed by OpenZL as text | The same | An AVIF file at one size, usually larger than the drawing | Smallest |
| Compatibility | A new `kind`: an earlier reader skips the resource and shows the alternative text | An earlier reader hands SVG to its AVIF decoder and fails on it | Every reader shows it | Nothing outside the format reads it |
| Evolution | A later picture format is one more kind | Every later format is another sniffing rule | Nothing to evolve | A specification to maintain |
| Unpacked folder | `img/map.svg` opens in any browser | The same | `img/map.avif` | A file no tool opens |

**Chosen: A.**

## Trade-off analysis

- **C** asks nothing of a reader and gives up what makes a drawing a drawing:
  sharp edges at any size, and a small file.
- **D** would let the format decide what a drawing may hold, at the price of
  a renderer and an editor nobody else has. SVG is what EPUB, HTML and every
  drawing tool already write.
- **B** saves a code but breaks the promise of the `kind` column: an earlier
  reader would take every SVG for an AVIF file it cannot decode, instead of
  skipping a resource it does not know.
- **A** keeps that promise. The price is SVG itself: a large language with
  scripts, styles and references. The format answers it with the static
  mode above, which a writer is asked to produce and a reader to enforce,
  and the converter of this repository writes documents that have nothing
  else to remove (see "mbook-converter" in the [conversion
  rules](../../mbook-converter/conversion.md)).

## Format details

The details below are *proposed*: written into the draft, not yet confirmed
by the format author. The exception is the text blocks, which the format
author decided on 2026-12-11: an SVG document is text, held by a block as a
diagram is.

| Detail | Proposal |
| --- | --- |
| The code | `kind` 8 |
| The content | An SVG document in UTF-8, the root an `svg` element in the SVG namespace |
| The reference | The picture syntax, as for `kind` 2; no syntax of its own |
| The size columns | Non-zero: the size of the drawing at its natural scale, in CSS pixels (96 to the inch), rounded to whole pixels. A reader scales the drawing into that box. |
| What a writer stores | A static drawing: no `script`, `foreignObject`, animation elements or event attributes, no raster `image`, and no reference, in an attribute or a style, that is not a fragment of the same document |
| What a reader does with the rest | Draws the document in secure static mode: it runs no script, plays no animation and fetches nothing |
| Fonts | A writer should not depend on fonts a reader may lack; the converter draws text as outlines |
| Compression | As text: in a text block, or, in a frame of its own, by the default OpenZL graph; SVG shrinks several times |
| Text blocks | Decided: held by a text block like a diagram or a formula ([ADR-0012](0012-text-blocks.md)). A writer puts the vector pictures after the formulas, so that they share the blocks of the diagrams and formulas. |
| The recommended file name | `.svg` |
| The cover | Stays a picture of `kind` 2 |
| The format version | Stays 1.0, as for kinds 5 to 7; a reader of an earlier draft skips a vector picture with a frame of its own and shows the alternative text, and rejects a file whose text block holds one |
| Checking the document | Not a writer's duty. `mbook` stores the document as it is given and links no XML parser; a tool that writes one is expected to produce the static drawing above. |

## Consequences

- Easier: a drawing stays sharp at any size and is usually smaller than its
  AVIF.
- Easier: an unpacked book opens its drawings in any browser.
- Harder: a reader that shows them needs an SVG renderer, a large
  dependency, and must bound the work it does for one document.
- Harder: the format relies on writers and readers for the static mode;
  nothing in the file proves that a document is static.
- Harder: a drawing is not shown in the colours of a night page; it has the
  colours its author gave it.
- To revisit: whether the static profile should become a **MUST** for
  writers, checked by `mbook`; whether a vector picture may be a cover;
  whether a drawing may adapt to the page tone, as a diagram does.

## Action items

1. [x] Reader: give `kind` 8 picture ids and its size; read it as a picture
   of another format.
2. [x] Writer: store an SVG document with the size its writer gives, in the
   text blocks of the diagrams and formulas, or compressed in a frame of its
   own when blocks are off.
3. [x] Converter: keep a drawing of EPUB and HTML as a vector picture,
   normalised by `usvg`; draw it as AVIF when it holds a raster picture, when
   it is the cover, or when the caller asks for AVIF.
4. [x] Application: draw vector pictures in the reader and the editor.
5. [x] Reader and writer: hold vector pictures in text blocks (2026-12-11).
6. [ ] The format author confirms the other details above.
