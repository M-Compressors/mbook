//! Vector pictures: SVG documents stored as resources of kind 8, shown the
//! way an AVIF picture is.

use crate::raw::{Column, Content, META, RESOURCES, Raw};
use crate::sample;
use crate::texts::{CH01, CH02};
use mbook::{
    Book, BookReader, Destination, Error, PictureFormat, ProblemKind, ResourceKind, Result, Size,
    WriteOptions,
};
use std::fmt::Write as _;
use std::io::Cursor;

/// A drawing of 160 by 90 pixels with a red circle.
const SUN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 90">
  <circle cx="80" cy="45" r="40" fill="#c33"/>
</svg>
"##;

/// The size of the drawing.
const SUN_SIZE: Size = Size {
    width: 160,
    height: 90,
};

/// The example book with the drawing and a chapter that shows it.
fn with_sun() -> Result<Book> {
    let mut book = sample::book()?;
    book.add_svg("img/sun.svg", SUN, SUN_SIZE)?;
    book.add_chapter("ch03.md", "# Chapter 3. Noon\n\n![The sun](img/sun.svg)\n")?;
    Ok(book)
}

fn written(book: &Book) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    book.write(&mut bytes)?;
    Ok(bytes)
}

fn open(bytes: Vec<u8>) -> Result<BookReader<Cursor<Vec<u8>>>> {
    BookReader::new(Cursor::new(bytes))
}

#[test]
fn an_svg_document_is_kept_as_a_vector_picture_of_the_given_size() -> Result<()> {
    let book = with_sun()?;
    let picture = book.picture("img/sun.svg").map(|p| (p.format(), p.size()));
    assert_eq!(picture, Some((PictureFormat::Svg, SUN_SIZE)));
    Ok(())
}

#[test]
fn a_vector_picture_is_written_as_kind_8_with_its_size() -> Result<()> {
    let reader = open(written(&with_sun()?)?)?;
    let row = reader
        .resources()
        .find(|row| row.path == "img/sun.svg")
        .map(|row| (row.kind, row.size));
    let size = Size {
        width: 160,
        height: 90,
    };
    assert_eq!(row, Some((ResourceKind::VectorPicture, Some(size))));
    let formats: Vec<_> = reader.pictures().map(|p| (p.path, p.format)).collect();
    assert_eq!(
        formats,
        [
            ("img/cover.avif", PictureFormat::Avif),
            ("img/fig-1.avif", PictureFormat::Avif),
            ("img/sun.svg", PictureFormat::Svg),
        ]
    );
    Ok(())
}

#[test]
fn a_vector_picture_reads_back_as_the_document() -> Result<()> {
    let mut reader = open(written(&with_sun()?)?)?;
    let entry = reader
        .find_picture("img/sun.svg")
        .map(|p| (p.id, p.decoded_len));
    let Some((id, len)) = entry else {
        panic!("the picture must be listed");
    };
    assert_eq!(len, SUN.len() as u64);
    assert_eq!(reader.read_picture(id)?, SUN.as_bytes());
    Ok(())
}

#[test]
fn a_chapter_shows_a_vector_picture_by_its_path() -> Result<()> {
    let book = with_sun()?;
    assert_eq!(book.check(), Ok(()));
    let reader = open(written(&book)?)?;
    let chapter = reader.find_chapter("ch03.md").map(|c| c.id);
    let Some(chapter) = chapter else {
        panic!("the chapter must be listed");
    };
    let Destination::Picture(id) = reader.resolve(chapter, "img/sun.svg")? else {
        panic!("the destination must be a picture");
    };
    let format = reader.picture(id).map(|picture| picture.format);
    assert_eq!(format, Some(PictureFormat::Svg));
    Ok(())
}

#[test]
fn a_loaded_book_keeps_its_vector_pictures_and_writes_the_same_bytes() -> Result<()> {
    let bytes = written(&with_sun()?)?;
    let loaded = Book::read(Cursor::new(bytes.clone()))?;
    let picture = loaded.picture("img/sun.svg");
    let kept = picture.map(|p| (p.format(), p.data() == SUN.as_bytes()));
    assert_eq!(kept, Some((PictureFormat::Svg, true)));
    assert!(written(&loaded)? == bytes);
    Ok(())
}

#[test]
fn a_vector_picture_is_compressed() -> Result<()> {
    let mut drawing =
        String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"200\">");
    for step in 0..2000 {
        write!(
            drawing,
            "<rect x=\"{step}\" y=\"1\" width=\"2\" height=\"2\"/>"
        )
        .map_err(|_| Error::Limit("formatting failed"))?;
    }
    drawing.push_str("</svg>");
    let mut book = Book::new("Squares", "en")?;
    book.add_svg("img/squares.svg", drawing.as_str(), SUN_SIZE)?;
    let file = written(&book)?;
    assert!(file.len() * 4 < drawing.len(), "{} bytes", file.len());
    Ok(())
}

#[test]
fn a_document_is_stored_as_it_is_given() -> Result<()> {
    let mut book = Book::new("Kept", "en")?;
    let scripted = SUN.replace("<circle", "<script>alert(1)</script><circle");
    let picture = book.add_svg("img/sun.svg", scripted.as_str(), SUN_SIZE)?;
    assert_eq!(picture.data(), scripted.as_bytes());
    Ok(())
}

#[test]
fn an_empty_document_or_one_without_a_size_is_refused() -> Result<()> {
    let mut book = Book::new("Refused", "en")?;
    let empty = book.add_svg("img/a.svg", " \n", SUN_SIZE);
    assert!(matches!(
        empty,
        Err(Error::InvalidPicture("the SVG document is empty"))
    ));
    for size in [(0, 90), (160, 0)] {
        let size = Size {
            width: size.0,
            height: size.1,
        };
        let refused = book.add_svg("img/a.svg", SUN, size);
        assert!(matches!(
            refused,
            Err(Error::InvalidPicture("an SVG picture needs a size"))
        ));
    }
    let taken = book.add_svg("img/a.svg", SUN, SUN_SIZE).map(drop);
    let again = book.add_svg("img/a.svg", SUN, SUN_SIZE).map(drop);
    assert!(taken.is_ok() && matches!(again, Err(Error::DuplicatePath(_))));
    Ok(())
}

#[test]
fn an_svg_document_is_not_an_avif_picture() -> Result<()> {
    let mut book = Book::new("Drawn cover", "en")?;
    let refused = book.set_cover("img/sun.svg", SUN);
    assert!(matches!(refused, Err(Error::InvalidPicture(_))));
    assert_eq!((book.meta().cover(), book.pictures().len()), (None, 0));
    Ok(())
}

#[test]
fn a_cover_that_names_a_vector_picture_is_a_problem() -> Result<()> {
    let mut book = Book::new("Drawn cover", "en")?;
    book.add_svg("img/sun.svg", SUN, SUN_SIZE)?;
    book.meta_mut().set_cover("img/sun.svg")?;
    let problems = book.check().err().map(|problems| {
        let kinds: Vec<_> = problems.iter().map(|p| p.kind.clone()).collect();
        kinds
    });
    assert_eq!(problems, Some(vec![ProblemKind::MissingCover]));
    Ok(())
}

/// The example built by hand, with its figure, resource 8, replaced by the
/// drawing as a vector picture.
fn drawn_figure(raw: Raw) -> Raw {
    raw.with(|raw| {
        let rows = &mut raw.tables[RESOURCES];
        let last = rows[0].bytes_mut().len() - 1;
        rows[0].bytes_mut()[last] = 8;
        rows[1].text_mut()[last] = "img/sun.svg".to_owned();
        rows[2].words_mut()[last] = 160;
        rows[3].words_mut()[last] = 90;
        if let Some(figure) = raw.contents.last_mut() {
            *figure = SUN.as_bytes().to_vec().into();
        }
    })
}

#[test]
fn a_reader_reads_a_vector_picture_of_a_file_built_by_hand() -> Result<()> {
    let bytes = drawn_figure(Raw::example())
        .build()
        .map_err(Error::Container)?;
    let mut reader = open(bytes)?;
    let entry = reader
        .find_picture("img/sun.svg")
        .map(|p| (p.id, p.format, p.size));
    let Some((id, format, size)) = entry else {
        panic!("the picture must be listed");
    };
    assert_eq!(
        (format, size.width, size.height),
        (PictureFormat::Svg, 160, 90)
    );
    assert_eq!(reader.read_picture(id)?, SUN.as_bytes());
    Ok(())
}

/// The example in a text block, with the drawing as the last row of the
/// run of the block, held by it as its third text.
fn drawing_in_the_block() -> Raw {
    drawn_figure(Raw::blocked()).with(|raw| {
        let len = u32::try_from(SUN.len()).unwrap_or(u32::MAX);
        if let Some(length) = raw.lengths_mut().last_mut() {
            *length = len;
        }
        raw.contents.pop();
        raw.contents[1] = Content::Table(vec![Column::text(&[CH01, CH02, SUN])]);
    })
}

#[test]
fn a_vector_picture_in_the_run_of_a_text_block_is_read_from_the_block() -> Result<()> {
    let bytes = drawing_in_the_block().build().map_err(Error::Container)?;
    let mut reader = open(bytes)?;
    let kinds: Vec<_> = reader.resources().skip(5).map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            ResourceKind::Picture,
            ResourceKind::TextBlock,
            ResourceKind::Text,
            ResourceKind::Text,
            ResourceKind::VectorPicture,
        ]
    );
    let entry = reader
        .find_picture("img/sun.svg")
        .map(|p| (p.id, p.decoded_len));
    let Some((id, len)) = entry else {
        panic!("the picture must be listed");
    };
    assert_eq!(len, SUN.len() as u64);
    assert_eq!(reader.read_picture(id)?, SUN.as_bytes());
    Ok(())
}

#[test]
fn a_book_loads_a_vector_picture_held_by_a_text_block() -> Result<()> {
    let bytes = drawing_in_the_block().build().map_err(Error::Container)?;
    let book = Book::read(bytes.as_slice())?;
    let picture = book.picture("img/sun.svg");
    let kept = picture.map(|p| (p.format(), p.size(), p.data() == SUN.as_bytes()));
    assert_eq!(kept, Some((PictureFormat::Svg, SUN_SIZE, true)));
    Ok(())
}

#[test]
fn a_vector_picture_is_written_in_a_text_block_after_the_pictures() -> Result<()> {
    let mut reader = open(written(&with_sun()?)?)?;
    let kinds: Vec<_> = reader.resources().skip(5).map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            ResourceKind::Picture,
            ResourceKind::TextBlock,
            ResourceKind::Text,
            ResourceKind::Text,
            ResourceKind::Text,
            ResourceKind::Picture,
            ResourceKind::TextBlock,
            ResourceKind::VectorPicture,
        ]
    );
    let id = reader.find_picture("img/sun.svg").map(|p| p.id);
    let Some(id) = id else {
        panic!("the picture must be listed");
    };
    assert_eq!(reader.read_picture(id)?, SUN.as_bytes());
    Ok(())
}

#[test]
fn a_block_size_of_zero_writes_a_vector_picture_as_a_record_of_its_own() -> Result<()> {
    let mut options = WriteOptions::default();
    options.text_block_size = 0;
    let mut bytes = Vec::new();
    with_sun()?.write_with(&mut bytes, &options)?;
    let reader = open(bytes)?;
    let kinds: Vec<_> = reader.resources().skip(5).map(|row| row.kind).collect();
    assert_eq!(
        kinds,
        [
            ResourceKind::Picture,
            ResourceKind::Text,
            ResourceKind::Text,
            ResourceKind::Text,
            ResourceKind::Picture,
            ResourceKind::VectorPicture,
        ]
    );
    Ok(())
}

/// The example built by hand, with its figure replaced by bytes that are
/// not UTF-8 under the kind and size of the drawing.
fn garbled_drawing() -> Raw {
    drawn_figure(Raw::example()).with(|raw| {
        if let Some(figure) = raw.contents.last_mut() {
            *figure = b"<svg>\xff</svg>".to_vec().into();
        }
    })
}

#[test]
fn a_book_with_a_vector_picture_that_is_not_utf8_does_not_load() -> Result<()> {
    let bytes = garbled_drawing().build().map_err(Error::Container)?;
    let loaded = Book::read(bytes.as_slice());
    let Err(Error::Malformed { resource, reason }) = loaded else {
        panic!("the book must be refused, not {loaded:?}");
    };
    assert_eq!((resource, reason), (8, "the SVG document is not UTF-8"));
    Ok(())
}

#[test]
fn a_reader_gives_the_bytes_of_a_vector_picture_as_they_are() -> Result<()> {
    let bytes = garbled_drawing().build().map_err(Error::Container)?;
    let mut reader = open(bytes)?;
    let id = reader.find_picture("img/sun.svg").map(|p| p.id);
    let Some(id) = id else {
        panic!("the picture must be listed");
    };
    assert_eq!(reader.read_picture(id)?, b"<svg>\xff</svg>");
    Ok(())
}

#[test]
fn a_reader_shows_no_cover_that_is_a_vector_picture() -> Result<()> {
    let raw = drawn_figure(Raw::example()).with(|raw| {
        let values = raw.tables[META][1].text_mut();
        if let Some(cover) = values.last_mut() {
            *cover = "img/sun.svg".to_owned();
        }
    });
    let mut reader = open(raw.build().map_err(Error::Container)?)?;
    assert_eq!(reader.meta().cover(), Some("img/sun.svg"));
    assert!(reader.cover().is_none());
    assert_eq!(reader.read_cover()?, None);
    Ok(())
}
