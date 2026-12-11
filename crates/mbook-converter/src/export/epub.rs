//! EPUB 3 with one XHTML document per chapter, written by `rbook`.

mod landmarks;

use std::collections::HashMap;
use std::io::Write;
use std::rc::Rc;

use mbook::{Book, PictureFormat};
use rbook::Epub;
use rbook::ebook::toc::TocEntryKind;
use rbook::epub::EpubChapter;
use rbook::epub::metadata::EpubVersion;
use rbook::epub::toc::DetachedEpubTocEntry;
use rbook::input::Batch;

use super::graphic::{Drawings, Graphic};
use super::markup::{
    CSS, DENSITY, Embedded, Layout, TEXT, chapter_file, chapter_html, contents, title_and_language,
};
use super::{Format, Result, export_error, picture};
use landmarks::{COVER_PAGE, Mark};

/// Where the package document is written. `rbook` would write
/// `OEBPS/package.opf`; the name most EPUB files use is kept.
const PACKAGE: &str = "OEBPS/content.opf";
/// The stylesheet every document of the book links to.
const STYLESHEET: &str = "stylesheet.css";

pub(super) fn write(book: &Book, sink: &mut impl Write) -> Result<()> {
    let meta = book.meta();
    let mut epub = Epub::builder()
        .package_location(PACKAGE)
        .identifier(meta.id())
        .title(meta.title())
        .language(Batch(meta.languages()))
        .author(Batch(meta.authors()))
        .tag(Batch(meta.genres()))
        .resource((STYLESHEET, CSS));
    if let Some(description) = meta.annotation() {
        epub = epub.description(description);
    }
    if let Some(date) = meta.date() {
        epub = epub.published_date(date);
    }

    let (title, lang) = title_and_language(book);
    let document = |body: &str| {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xml:lang=\"{lang}\"><head><title>{title}</title><link rel=\"stylesheet\" href=\"{STYLESHEET}\" /></head><body>{body}</body></html>"
        )
    };
    let mut pictures = HashMap::new();
    let mut cover = false;
    for (index, source) in book.pictures().iter().enumerate() {
        // An SVG picture stays a drawing: SVG is a core media type of EPUB.
        if source.format() == PictureFormat::Svg {
            let name = format!("image-{}.svg", index + 1);
            epub = epub.resource((name.as_str(), source.data().to_vec()));
            pictures.insert(source.path(), name);
            continue;
        }
        let name = format!("image-{}.png", index + 1);
        let png = picture::png(source, Format::Epub)?.bytes.clone();
        if meta.cover() == Some(source.path()) {
            let page = document(&format!("<p><img src=\"{name}\" alt=\"Cover\" /></p>"));
            epub = epub
                .cover_image((name.as_str(), png))
                .chapter(EpubChapter::unlisted(COVER_PAGE).xhtml(page));
            cover = true;
        } else {
            epub = epub.resource((name.as_str(), png));
        }
        pictures.insert(source.path(), name);
    }

    let mut drawings = Drawings::new(Format::Epub, TEXT, DENSITY);
    let mut figures = HashMap::new();
    let mut resources = Vec::new();
    let mut entries = Vec::new();
    for (index, _) in book.chapters().iter().enumerate() {
        let body = chapter_html(book, index, &Layout::Epub, |graphic| {
            if let Graphic::Picture(source) = graphic {
                return Ok(pictures.get(source.path()).cloned().map(Embedded::Picture));
            }
            let Some(drawn) = drawings.draw(graphic)? else {
                return Ok(None);
            };
            let url = figures
                .entry(graphic.key())
                .or_insert_with(|| {
                    let name = format!("figure-{}.png", resources.len() + 1);
                    resources.push((name.clone(), Rc::clone(&drawn)));
                    name
                })
                .clone();
            Ok(Some(Embedded::Figure { url, drawn }))
        })?;
        let file = chapter_file(index);
        epub = epub.chapter(EpubChapter::unlisted(file.as_str()).xhtml(document(&body)));
        let listed = contents(book, index, &Layout::Epub);
        if listed.is_empty() {
            entries.push((1, format!("Chapter {}", index + 1), file));
        } else {
            entries.extend(listed);
        }
    }
    if book.chapters().is_empty() {
        let file = chapter_file(0);
        let body = document(&format!("<h1>{title}</h1>"));
        epub = epub.chapter(EpubChapter::unlisted(file.as_str()).xhtml(body));
        entries.push((1, meta.title().to_owned(), file));
    }
    for (name, drawn) in &resources {
        epub = epub.resource((name.as_str(), drawn.png.bytes.clone()));
    }

    let mut epub = epub.build();
    navigation(
        &mut epub,
        meta.title(),
        &nested(entries),
        &landmarks::marks(book, cover),
    );
    let bytes = epub
        .write()
        .to_vec()
        .map_err(|error| export_error(Format::Epub, error))?;
    sink.write_all(&bytes).map_err(Into::into)
}

/// The roots of the table of contents that `rbook` writes the navigation
/// documents and the guide from. The contents are given twice: the
/// navigation document of EPUB 3 is headed "Contents", and the NCX of EPUB 2
/// takes the title of its root as the title of the book. Each landmark is
/// given twice as well, with its type of either version.
fn navigation(epub: &mut Epub, title: &str, contents: &[DetachedEpubTocEntry], marks: &[Mark]) {
    let mut toc = epub.toc_mut();
    for (version, label) in [
        (EpubVersion::EPUB3, "Contents"),
        (EpubVersion::EPUB2, title),
    ] {
        let root = DetachedEpubTocEntry::new(label).children(Batch(contents.iter().cloned()));
        toc.insert_root(TocEntryKind::Toc, version, root);
    }
    if marks.is_empty() {
        return;
    }
    let navigation = marks.iter().map(|mark| entry(mark, mark.semantic));
    let root = DetachedEpubTocEntry::new("Landmarks").children(Batch(navigation));
    toc.insert_root(TocEntryKind::Landmarks, EpubVersion::EPUB3, root);
    let guide = marks.iter().map(|mark| entry(mark, &mark.guide));
    let root = DetachedEpubTocEntry::new("Guide").children(Batch(guide));
    toc.insert_root(TocEntryKind::Landmarks, EpubVersion::EPUB2, root);
}

/// The entry of the navigation or the guide for `mark`, as the type `kind`.
fn entry(mark: &Mark, kind: &str) -> DetachedEpubTocEntry {
    DetachedEpubTocEntry::new(mark.title.as_str())
        .kind(kind)
        .href(mark.href.as_str())
}

/// The entries of the contents, `(level, title, href)` in reading order,
/// as a tree: an entry holds the entries after it of a deeper level, up to
/// the next entry of its own level or above.
fn nested(entries: Vec<(usize, String, String)>) -> Vec<DetachedEpubTocEntry> {
    let mut roots = Vec::new();
    // The open entries, the deepest last.
    let mut open: Vec<(usize, DetachedEpubTocEntry)> = Vec::new();
    let close = |open: &mut Vec<(usize, DetachedEpubTocEntry)>, roots: &mut Vec<_>| {
        if let Some((_, done)) = open.pop() {
            match open.last_mut() {
                Some((_, parent)) => parent.as_mut().push(done),
                None => roots.push(done),
            }
        }
    };
    for (level, title, href) in entries {
        while open.last().is_some_and(|(open, _)| *open >= level) {
            close(&mut open, &mut roots);
        }
        open.push((level, DetachedEpubTocEntry::new(title).href(href)));
    }
    while !open.is_empty() {
        close(&mut open, &mut roots);
    }
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(entries: &[DetachedEpubTocEntry]) -> String {
        entries
            .iter()
            .map(|entry| {
                let entry = entry.as_view();
                let children: Vec<_> = entry.iter().map(|child| child.to_detached()).collect();
                if children.is_empty() {
                    entry.label().to_owned()
                } else {
                    format!("{}({})", entry.label(), shape(&children))
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn flat(entries: &[(usize, &str)]) -> Vec<(usize, String, String)> {
        entries
            .iter()
            .map(|&(level, title)| (level, title.to_owned(), format!("{title}.xhtml")))
            .collect()
    }

    #[test]
    fn deeper_entries_are_nested_under_the_entry_before_them() {
        let tree = nested(flat(&[(1, "a"), (2, "b"), (3, "c"), (2, "d"), (1, "e")]));
        assert_eq!(shape(&tree), "a(b(c) d) e");
    }

    #[test]
    fn an_entry_deeper_than_any_before_it_is_a_root() {
        let tree = nested(flat(&[(2, "a"), (1, "b"), (3, "c")]));
        assert_eq!(shape(&tree), "a b(c)");
    }

    #[test]
    fn no_entries_make_no_tree() {
        assert_eq!(nested(Vec::new()), Vec::new());
    }
}
