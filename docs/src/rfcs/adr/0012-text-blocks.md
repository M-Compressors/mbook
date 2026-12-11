# ADR-0012: Consecutive text resources may share one frame, a text block

**Status:** Accepted\
**Date:** 2026-12-10\
**Deciders:** Format author

## Context

Every resource is its own frame ([ADR-0001](0001-independent-frames.md)), so
every chapter is compressed with an empty window. That record estimated the
cost at 15–20% of the text and left two ways to recover it open: a shared
dictionary, and a larger unit of compression.

Measured with mopenzl 0.2.10 on two converted books (613 KB and 1.2 MB of
Markdown in 11 and 13 chapters), and on the same text cut into small
chapters, as an FB2 file with many sections converts:

| Chapters | One frame per chapter | One frame for the whole text | Per-book dictionary, best size | Blocks of 64 KiB | Blocks of 256 KiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| 11, about 56 KB each | 209,552 | −9.8% | +0.2% | −0.3% | −5.4% |
| 13, about 94 KB each | 309,872 | −11.7% | +1.9% | −0.1% | −5.0% |
| 306, 2 KiB each | 315,670 | −40.1% | −19.7% | −31.5% | −37.1% |
| 605, 2 KiB each | 549,607 | −50.2% | −29.4% | −38.8% | −46.9% |

- **A dictionary** trained on the book itself (ZDICT, 4 to 110 KiB) has to be
  stored in the file, and it repeats the text it was trained on. It makes
  books with large chapters larger and recovers less than half of the loss
  for small ones. Neither mopenzl nor any maintained pure-Rust crate trains
  dictionaries.
- **Several chapters in one frame** recover most of the loss, but only in
  one shape. Given as separate serial inputs of one frame, chapters are
  still compressed one by one (−0% to −2%). Given as the elements of one
  string column, they share one window and compress as well as their
  concatenation.
- A block of 256 KiB decodes in less than 0.2 ms, so a reader that decodes
  a whole block to show one chapter of it stays far below a frame of
  animation.

Everything else in the file names a chapter by its resource number: `toc`,
`anchors`, landmarks, links through `path`, and the anchor table before a
chapter. A reader also needs the length of every chapter when it opens a
file, to check offsets and to estimate where a position lies in the book.

## Decision

A writer may store consecutive text resources together in a *text block*:
a resource of `kind` 7 whose frame is a table of one string column, one
element per resource it holds.

- The rows of `resources` still describe every chapter, diagram and formula,
  and keep their numbers. A row that a block holds has no record of its own
  in the container: the resource table has one row per record plus one per
  held resource.
- A block holds the rows of `kind` 1, 5, 6 and 8 that follow it, up to the
  next row of another kind. Chapter anchor tables between them are records
  of their own and do not end the run. Vector pictures (`kind` 8,
  [ADR-0013](0013-vector-pictures.md)) are SVG documents, text like a
  diagram, and joined the list on 2026-12-11.
- A new column of `resources`, `length`, gives the decoded length of every
  held resource, so that a reader knows it without decoding the block.

```mermaid
flowchart LR
    subgraph rows["resources rows"]
        r5["5 · kind 7<br/>block"]
        r6["6 · kind 1<br/>ch01.md, length 279"]
        r7["7 · kind 3<br/>anchors of ch02"]
        r8["8 · kind 1<br/>ch02.md, length 101"]
        r9["9 · kind 2<br/>img/fig-1.avif"]
    end
    subgraph records["container records"]
        k5["record 5<br/>string column:<br/>ch01, ch02"]
        k6["record 6<br/>anchor table"]
        k7["record 7<br/>AVIF"]
    end
    r5 --> k5
    r6 -. "element 0" .-> k5
    r7 --> k6
    r8 -. "element 1" .-> k5
    r9 --> k7
```

## Options considered

| Dimension | A: text blocks, held rows keep their numbers | B: a shared dictionary per book | C: blocks addressed as (block, element) | D: one frame per chapter, as before |
| --- | --- | --- | --- | --- |
| Reader complexity | A map from row to record, built once from the resource table; one string column to split | A dictionary bundle to load before any text frame | Every position, link and table gains an element index | None |
| File size | −5% to −47% of the text, by chapter size; nothing extra is stored | +2% to −29%: the dictionary is stored and repeats the text | As A | The baseline |
| Compatibility | A reader of the earlier draft rejects a file with blocks (rows and records no longer match); a file without blocks is unchanged | Earlier readers cannot decode any text frame; frames need the bundle to decode anywhere | Every table changes shape | Unchanged |
| Evolution | The writer chooses the size of a block; a reader needs no setting | Training parameters, dictionary sizes and a trainer to maintain | A second kind of address everywhere positions appear | The loss stays |
| Random access | One block is decoded to show one of its chapters | Unchanged | As A | Unchanged |

**Chosen: A.**

## Trade-off analysis

- **D** keeps the format simplest and loses the most on exactly the books
  that are made of many small parts: collections, dictionaries, FB2 books
  split at every section.
- **B** looked like the obvious way to share context, and the measurements
  turned it down. A dictionary trained on the book is a second copy of the
  book's commonest text, and that copy has to be stored. It pays only when
  chapters are small, and then less than a block does.
- **C** is the most explicit, but a position would stop being a pair of
  numbers, and `toc`, `anchors`, landmarks and links would all change.
- **A** keeps every existing address. What changes is only where the bytes
  of a resource are: in a record of its own, or in an element of a block.
  The cost is a reader that maps rows to records instead of assuming they
  are the same, and the loss of compatibility with readers of the earlier
  draft.

## Format details

The format author confirmed text blocks, and that they are part of version
1.0 while the format is a draft, on 2026-12-10, and the details below on
2026-12-11. On 2026-12-11 the format author also asked for vector pictures
to be held by blocks, as diagrams are.

| Detail | Decision |
| --- | --- |
| The code | `kind` 7 |
| What a block holds | Rows of `kind` 1, 5, 6 and 8 after it, up to a row of another kind than 1, 3, 5, 6 and 8, or the end of the table |
| The frame | A table of one string column, `text`; element *i* is the *i*-th row the block holds |
| The length of a held resource | Column 4 of `resources`, `length` (`u32`); zero in every other row |
| A table without `length` | Allowed, and read as zeros, so files written before blocks stay valid |
| A block that holds nothing | Not allowed |
| The size of a block | Chosen by the writer; a reader has no limit of its own beyond the resource limit |

## Consequences

- Easier: books of many small chapters are much smaller, and so are the
  diagrams, formulas and vector pictures, which are text too.
- Easier: the tables, positions and links are unchanged; a writer that does
  not use blocks writes the same bytes as before.
- Harder: a reader decodes a whole block to show one chapter; it may keep
  the last block to read the next chapter without decoding it again.
- Harder: readers written for the earlier draft reject a file with blocks
  with an error about the resource table, not about the version.
- Harder: an error in a block is an error of every resource it holds.
- Harder: which kinds a block holds is a list every reader keeps. A reader
  cannot tell that a block holds a row of a kind it does not know, so it
  counts that row as a record and rejects the file. A kind can therefore
  join the list only while no reader of the list without it is in use;
  vector pictures joined before either was released.
- To revisit: whether a reader should be told the largest block it may
  meet.

## Action items

1. [x] Reader: map rows to records, read held resources from their block.
2. [x] Writer: pack chapters, diagrams and formulas into blocks up to a size
   chosen in the options.
3. [ ] Measure blocks on real books of many sections (FB2) and choose the
   default size again.
