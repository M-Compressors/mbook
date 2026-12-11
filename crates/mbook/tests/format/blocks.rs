//! Text blocks: consecutive chapters, diagrams and formulas written in one
//! frame, and read back one by one.

use crate::sample;
use crate::texts::{CH01, CH02, CH03, DIAGRAM, FORMULA, named_offset};
use mbook::{
    Book, BookReader, ChapterId, Destination, Error, Position, ResourceKind, Result, Size,
    WriteOptions,
};
use std::io::Cursor;

/// The example book written with the default options, as a checked-in file.
const FIXTURE: &[u8] = include_bytes!("../fixtures/example-blocks.mbook");

/// A book written with text blocks of up to `block_size` bytes.
fn written_in_blocks(book: &Book, block_size: u64) -> Result<Vec<u8>> {
    let mut options = WriteOptions::default();
    options.text_block_size = block_size;
    let mut bytes = Vec::new();
    book.write_with(&mut bytes, &options)?;
    Ok(bytes)
}

/// A book written with the default options.
fn written(book: &Book) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    book.write(&mut bytes)?;
    Ok(bytes)
}

fn open(bytes: Vec<u8>) -> Result<BookReader<Cursor<Vec<u8>>>> {
    BookReader::new(Cursor::new(bytes))
}

/// The kinds of the resources after the five fixed ones.
fn kinds<R: std::io::Read + std::io::Seek>(reader: &BookReader<R>) -> Vec<ResourceKind> {
    reader.resources().skip(5).map(|row| row.kind).collect()
}

/// The ids of the chapters of a reader, in reading order.
fn chapter_ids<R: std::io::Read + std::io::Seek>(reader: &BookReader<R>) -> Vec<ChapterId> {
    reader.chapters().map(|chapter| chapter.id).collect()
}

/// A book of chapters of these lengths, named `a.md`, `b.md` and so on.
fn book_of(lens: &[usize]) -> Result<Book> {
    let mut book = Book::new("Lengths", "en")?;
    for (name, &len) in ('a'..).zip(lens) {
        let mut text = format!("# {name}\n\n");
        text.push_str(&"x".repeat(len.saturating_sub(text.len() + 1)));
        text.push('\n');
        book.add_chapter(format!("{name}.md"), text)?;
    }
    Ok(book)
}

#[test]
fn by_default_the_chapters_of_the_example_share_one_text_block() -> Result<()> {
    let reader = open(FIXTURE.to_vec())?;
    assert_eq!(
        kinds(&reader),
        [
            ResourceKind::Picture,
            ResourceKind::TextBlock,
            ResourceKind::Text,
            ResourceKind::Text,
            ResourceKind::Picture,
        ]
    );
    let numbers: Vec<_> = chapter_ids(&reader).iter().map(|id| id.number()).collect();
    assert_eq!(numbers, [7, 8]);
    Ok(())
}

#[test]
fn a_held_chapter_has_the_length_of_its_text_before_it_is_read() -> Result<()> {
    let reader = open(FIXTURE.to_vec())?;
    let lens: Vec<_> = reader
        .chapters()
        .map(|chapter| chapter.decoded_len)
        .collect();
    let len = |text: &str| u64::try_from(text.len()).unwrap_or(u64::MAX);
    assert_eq!(lens, [len(CH01), len(CH02)]);
    Ok(())
}

#[test]
fn the_chapters_of_a_block_read_as_they_were_given() -> Result<()> {
    let mut reader = open(FIXTURE.to_vec())?;
    let mut texts = Vec::new();
    for id in chapter_ids(&reader) {
        texts.push(reader.read_chapter(id)?);
    }
    assert_eq!(texts, [CH01, CH02]);
    Ok(())
}

#[test]
fn contents_and_links_name_the_rows_of_held_chapters() -> Result<()> {
    let reader = open(FIXTURE.to_vec())?;
    let listed: Vec<_> = reader
        .toc()
        .iter()
        .map(|entry| entry.position.chapter.number())
        .collect();
    assert_eq!(listed, [7, 7, 8]);
    let ids = chapter_ids(&reader);
    let station = reader.anchors(ids[0])[1].offset;
    assert_eq!(
        reader.resolve(ids[1], "ch01.md#the-station"),
        Ok(Destination::Chapter(Position {
            chapter: ids[0],
            offset: station
        }))
    );
    Ok(())
}

#[test]
fn a_book_in_blocks_survives_being_written_and_read() -> Result<()> {
    let book = sample::book()?;
    let read = Book::read(FIXTURE)?;
    assert_eq!(read.chapters(), book.chapters());
    assert_eq!(read.pictures(), book.pictures());
    assert_eq!(open(FIXTURE.to_vec())?.load()?, read);
    Ok(())
}

#[test]
fn a_loaded_book_in_blocks_writes_back_to_the_same_bytes() -> Result<()> {
    let book = Book::read(FIXTURE)?;
    assert!(written(&book)? == FIXTURE);
    Ok(())
}

#[test]
fn a_block_size_of_zero_writes_no_blocks() -> Result<()> {
    let reader = open(written_in_blocks(&sample::book()?, 0)?)?;
    assert!(!kinds(&reader).contains(&ResourceKind::TextBlock));
    Ok(())
}

#[test]
fn a_block_takes_the_chapters_that_fit_in_its_size() -> Result<()> {
    let book = book_of(&[100, 100, 100, 100])?;
    let reader = open(written_in_blocks(&book, 250)?)?;
    assert_eq!(
        kinds(&reader),
        [
            ResourceKind::TextBlock,
            ResourceKind::Text,
            ResourceKind::Text,
            ResourceKind::TextBlock,
            ResourceKind::Text,
            ResourceKind::Text,
        ]
    );
    Ok(())
}

#[test]
fn a_chapter_larger_than_a_block_is_a_block_of_its_own() -> Result<()> {
    let book = book_of(&[100, 1000, 100])?;
    let mut reader = open(written_in_blocks(&book, 250)?)?;
    assert_eq!(
        kinds(&reader),
        [
            ResourceKind::TextBlock,
            ResourceKind::Text,
            ResourceKind::TextBlock,
            ResourceKind::Text,
            ResourceKind::TextBlock,
            ResourceKind::Text,
        ]
    );
    let ids = chapter_ids(&reader);
    assert_eq!(reader.read_chapter(ids[1])?.len(), 1000);
    Ok(())
}

#[test]
fn the_resource_limit_bounds_the_size_of_a_block() -> Result<()> {
    let book = book_of(&[100, 100, 100, 100])?;
    let mut options = WriteOptions::default();
    options.limits.max_resource_bytes = 250;
    let mut bytes = Vec::new();
    book.write_with(&mut bytes, &options)?;
    let blocks = kinds(&open(bytes)?)
        .into_iter()
        .filter(|kind| *kind == ResourceKind::TextBlock)
        .count();
    assert_eq!(blocks, 2);
    Ok(())
}

#[test]
fn a_chapter_that_fills_the_resource_limit_is_not_written_in_a_block() -> Result<()> {
    let book = book_of(&[100])?;
    let mut options = WriteOptions::default();
    options.limits.max_resource_bytes = 100;
    assert!(matches!(
        book.write_with(Vec::new(), &options),
        Err(Error::Limit(_))
    ));
    Ok(())
}

#[test]
fn an_anchor_table_stays_in_front_of_its_chapter_inside_a_block() -> Result<()> {
    let mut reader = open(written(&sample::annotated()?)?)?;
    assert_eq!(
        kinds(&reader),
        [
            ResourceKind::Picture,
            ResourceKind::TextBlock,
            ResourceKind::ChapterAnchors,
            ResourceKind::Text,
            ResourceKind::Text,
            ResourceKind::Text,
            ResourceKind::Picture,
        ]
    );
    let ids = chapter_ids(&reader);
    let names: Vec<_> = reader
        .read_extra_anchors(ids[0])?
        .into_iter()
        .map(|anchor| anchor.name)
        .collect();
    assert_eq!(names, ["fig-1", "remark"]);
    assert_eq!(
        reader.read_resolve(ids[2], "ch01.md#fig-1")?,
        Destination::Chapter(Position {
            chapter: ids[0],
            offset: named_offset("fig-1")
        })
    );
    assert_eq!(reader.read_chapter(ids[2])?, CH03);
    Ok(())
}

#[test]
fn an_annotated_book_in_blocks_loads_and_writes_back_to_the_same_bytes() -> Result<()> {
    let first = written(&sample::annotated()?)?;
    let loaded = open(first.clone())?.load()?;
    assert_eq!(loaded, Book::read(first.as_slice())?);
    assert!(written(&loaded)? == first);
    Ok(())
}

#[test]
fn landmarks_name_the_rows_of_held_chapters() -> Result<()> {
    let mut reader = open(written(&sample::with_landmarks()?)?)?;
    let ids = chapter_ids(&reader);
    let chapters: Vec<_> = reader
        .read_landmarks()?
        .into_iter()
        .map(|landmark| landmark.position.chapter)
        .collect();
    assert_eq!(chapters, [ids[0], ids[0], ids[0], ids[1]]);
    Ok(())
}

#[test]
fn diagrams_and_formulas_share_a_block_after_the_pictures() -> Result<()> {
    let mut reader = open(written(&sample::illustrated()?)?)?;
    assert_eq!(
        kinds(&reader),
        [
            ResourceKind::Picture,
            ResourceKind::TextBlock,
            ResourceKind::Text,
            ResourceKind::Text,
            ResourceKind::Text,
            ResourceKind::Picture,
            ResourceKind::TextBlock,
            ResourceKind::Diagram,
            ResourceKind::Formula,
        ]
    );
    let diagram = reader.diagrams().next().map(|entry| entry.id);
    let formula = reader.formulas().next().map(|entry| entry.id);
    let (Some(diagram), Some(formula)) = (diagram, formula) else {
        panic!("the illustrated example has a diagram and a formula");
    };
    assert_eq!(reader.read_diagram(diagram)?, DIAGRAM);
    assert_eq!(reader.read_formula(formula)?, FORMULA);
    Ok(())
}

#[test]
fn an_svg_picture_shares_the_block_of_the_diagrams_and_formulas() -> Result<()> {
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 4 3\"/>\n";
    let mut book = sample::illustrated()?;
    book.add_svg(
        "img/plan.svg",
        svg,
        Size {
            width: 4,
            height: 3,
        },
    )?;
    let mut reader = open(written(&book)?)?;
    assert_eq!(
        kinds(&reader)[5..],
        [
            ResourceKind::Picture,
            ResourceKind::TextBlock,
            ResourceKind::Diagram,
            ResourceKind::Formula,
            ResourceKind::VectorPicture,
        ]
    );
    let Some(id) = reader.find_picture("img/plan.svg").map(|entry| entry.id) else {
        panic!("the drawing is listed");
    };
    assert_eq!(reader.read_picture(id)?, svg.as_bytes());
    Ok(())
}

#[test]
fn an_illustrated_book_in_blocks_loads_like_the_book_it_was() -> Result<()> {
    let book = sample::illustrated()?;
    let bytes = written(&book)?;
    let read = Book::read(bytes.as_slice())?;
    assert_eq!(read.diagrams(), book.diagrams());
    assert_eq!(read.formulas(), book.formulas());
    assert_eq!(read.chapters(), book.chapters());
    assert_eq!(open(bytes)?.load()?, read);
    Ok(())
}

#[test]
fn short_chapters_in_blocks_make_a_smaller_file() -> Result<()> {
    let mut book = Book::new("Many short chapters", "en")?;
    for number in 0..64 {
        let text = format!(
            "# Section {number}\n\nThe keeper of the lighthouse wrote in the log that \
             the sea was calm, the lamp was lit and the ship from the north was late \
             again, as it had been every evening of that week.\n"
        );
        book.add_chapter(format!("s{number:02}.md"), text)?;
    }
    let flat = written_in_blocks(&book, 0)?;
    let blocked = written(&book)?;
    assert!(
        blocked.len() * 2 < flat.len(),
        "{} bytes in blocks, {} without",
        blocked.len(),
        flat.len()
    );
    Ok(())
}
