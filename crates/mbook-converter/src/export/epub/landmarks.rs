//! The landmarks of an exported EPUB.
//!
//! Each landmark is written twice: in the `landmarks` navigation of EPUB 3,
//! as a type of the EPUB structural semantics vocabulary, and in the guide
//! of the EPUB 2 package, as a type of the guide. `rbook` writes both from
//! two roots of the table of contents, one per version.

use mbook::Book;

use super::super::markup::epub_href;

/// The page that shows the cover picture.
pub(super) const COVER_PAGE: &str = "cover.xhtml";

/// A landmark as the EPUB lists it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Mark {
    /// The type of the EPUB structural semantics vocabulary, which the
    /// `landmarks` navigation of EPUB 3 uses.
    pub(super) semantic: &'static str,
    /// The type of the guide of EPUB 2: its own type for the kind, or
    /// `other.` and the semantic type when the guide has none, as the guide
    /// requires of a type it does not define.
    pub(super) guide: String,
    pub(super) title: String,
    pub(super) href: String,
}

/// What EPUB calls a kind of RFC 0001: the type of the structural semantics
/// vocabulary, the type of the guide of EPUB 2 if it has one, and the title
/// of a landmark that has none of its own, since a link of the navigation
/// must have text. `None` for `about-the-author` and the kinds for private
/// use, which EPUB has no type for.
fn vocabulary(kind: &str) -> Option<(&'static str, Option<&'static str>, &'static str)> {
    Some(match kind {
        "start" => ("bodymatter", Some("text"), "Start"),
        "title-page" => ("titlepage", Some("title-page"), "Title page"),
        "dedication" => ("dedication", Some("dedication"), "Dedication"),
        "epigraph" => ("epigraph", Some("epigraph"), "Epigraph"),
        "foreword" => ("foreword", Some("foreword"), "Foreword"),
        "preface" => ("preface", Some("preface"), "Preface"),
        "introduction" => ("introduction", None, "Introduction"),
        "prologue" => ("prologue", None, "Prologue"),
        "epilogue" => ("epilogue", None, "Epilogue"),
        "conclusion" => ("conclusion", None, "Conclusion"),
        "afterword" => ("afterword", None, "Afterword"),
        "acknowledgements" => (
            "acknowledgments",
            Some("acknowledgements"),
            "Acknowledgements",
        ),
        "appendix" => ("appendix", None, "Appendix"),
        "notes" => ("endnotes", Some("notes"), "Notes"),
        "glossary" => ("glossary", Some("glossary"), "Glossary"),
        "bibliography" => ("bibliography", Some("bibliography"), "Bibliography"),
        "index" => ("index", Some("index"), "Index"),
        "list-of-figures" => ("loi", Some("loi"), "List of figures"),
        "list-of-tables" => ("lot", Some("lot"), "List of tables"),
        "copyright" => ("copyright-page", Some("copyright-page"), "Copyright page"),
        "colophon" => ("colophon", Some("colophon"), "Colophon"),
        _ => return None,
    })
}

/// The landmarks of the EPUB, in order: the cover page when `cover`, then
/// the landmarks of the book that EPUB has a type for and that lead to a
/// chapter and an anchor of the book.
pub(super) fn marks(book: &Book, cover: bool) -> Vec<Mark> {
    let cover = cover.then(|| Mark {
        semantic: "cover",
        guide: "cover".to_owned(),
        title: "Cover".to_owned(),
        href: COVER_PAGE.to_owned(),
    });
    let landmarks = book.landmarks().iter().filter_map(|landmark| {
        let (semantic, guide, name) = vocabulary(&landmark.kind)?;
        let href = epub_href(book, &landmark.chapter, landmark.anchor.as_deref())?;
        let title = match landmark.title.trim() {
            "" => name,
            title => title,
        };
        Some(Mark {
            semantic,
            guide: guide.map_or_else(|| format!("other.{semantic}"), str::to_owned),
            title: title.to_owned(),
            href,
        })
    });
    cover.into_iter().chain(landmarks).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_but_about_the_author_has_a_type_that_is_read_back() {
        let kinds = [
            "start",
            "title-page",
            "dedication",
            "epigraph",
            "foreword",
            "preface",
            "introduction",
            "prologue",
            "epilogue",
            "conclusion",
            "afterword",
            "acknowledgements",
            "appendix",
            "notes",
            "glossary",
            "bibliography",
            "index",
            "list-of-figures",
            "list-of-tables",
            "copyright",
            "colophon",
        ];
        for kind in kinds {
            let (semantic, _, name) = vocabulary(kind).unwrap_or_default();
            assert!(!semantic.is_empty() && !name.is_empty(), "{kind}");
        }
        assert_eq!(vocabulary("about-the-author"), None);
        assert_eq!(vocabulary("x-private"), None);
    }
}
