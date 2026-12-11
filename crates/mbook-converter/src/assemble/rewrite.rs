//! Bringing the Markdown of a section into the dialect of RFC 0001 and into
//! the terms of the book: raw HTML is removed, and every link, picture and
//! mark gets the name it has after conversion.
//!
//! The text is changed at the positions the parser reports, so everything
//! that needs no change stays as the front end wrote it.

use super::syntax::{Context, Definition, Span, Syntax};
use crate::markdown as md;
use crate::report::{Warning, WarningKind};
use percent_encoding::percent_decode_str;
use std::collections::HashSet;
use std::ops::Range;

/// What a first look at a chapter finds.
#[derive(Debug, Default)]
pub(crate) struct Scan {
    /// The names of the marks, in the order they appear.
    pub(crate) marks: Vec<String>,
    /// Where each of those marks ends in the text.
    pub(crate) mark_ends: Vec<usize>,
    /// The destinations of every link, as written.
    pub(crate) links: Vec<String>,
    /// The text of the first top-level heading.
    pub(crate) heading: Option<String>,
    /// The identifiers of the definitions that pictures refer to.
    image_definitions: HashSet<String>,
    /// The destinations of the pictures, as written: those of images and of
    /// the definitions that pictures refer to.
    #[cfg(parallel_pictures)]
    pub(crate) pictures: Vec<String>,
}

/// The name a link reference definition gives to its line, when it is a
/// mark: `[name]: #name`.
fn mark_name(definition: &Definition) -> Option<String> {
    let name = percent_decode_str(definition.url.strip_prefix('#')?)
        .decode_utf8()
        .ok()?;
    (definition.label == *name).then(|| name.into_owned())
}

/// Looks at a chapter without changing it.
pub(crate) fn scan(syntax: &Syntax) -> Scan {
    let mut scan = Scan {
        heading: syntax.heading.clone(),
        ..Scan::default()
    };
    let mut mark_identifiers = Vec::new();
    for definition in &syntax.definitions {
        match mark_name(definition) {
            Some(name) => {
                mark_identifiers.push((definition.identifier.as_str(), name.clone()));
                scan.marks.push(name);
                scan.mark_ends.push(definition.range.end);
            }
            None => scan.links.push(definition.url.clone()),
        }
    }
    for span in &syntax.spans {
        match span {
            Span::Link { url, .. } => scan.links.push(url.clone()),
            Span::ImageReference { identifier, .. } => {
                scan.image_definitions.insert(identifier.clone());
            }
            _ => {}
        }
    }
    // A reference through a mark is a link to it.
    for span in &syntax.spans {
        if let Span::LinkReference { identifier, .. } = span {
            let mark = mark_identifiers.iter().find(|(id, _)| id == identifier);
            scan.links
                .extend(mark.map(|(_, name)| md::destination("", Some(name))));
        }
    }
    #[cfg(parallel_pictures)]
    {
        let mut pictures: Vec<(usize, &str)> = syntax
            .spans
            .iter()
            .filter_map(|span| match span {
                Span::Image { range, url, .. } => Some((range.start, url.as_str())),
                _ => None,
            })
            .chain(
                syntax
                    .definitions
                    .iter()
                    .filter(|definition| scan.image_definitions.contains(&definition.identifier))
                    .map(|definition| (definition.range.start, definition.url.as_str())),
            )
            .collect();
        pictures.sort_by_key(|(start, _)| *start);
        scan.pictures = pictures
            .into_iter()
            .map(|(_, url)| url.to_owned())
            .collect();
    }
    scan
}

/// What becomes of a link.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Fate {
    /// It leads out of the book and stays as it is.
    Keep,
    /// It leads to this destination now.
    Replace(String),
    /// It leads nowhere and becomes its text.
    Drop,
}

/// What a chapter is rewritten with.
pub(crate) struct Rules<'a> {
    /// The source's name for the section, for warnings.
    pub(crate) location: &'a str,
    /// Decides what becomes of a link, from its destination as written.
    pub(crate) link: &'a dyn Fn(&str) -> Fate,
    /// The path of a picture in the book, from its destination as written.
    pub(crate) picture: &'a mut dyn FnMut(&str) -> Option<String>,
    /// The name a mark has in the book; `None` when no link leads to it.
    pub(crate) mark: &'a dyn Fn(&str) -> Option<String>,
    /// Where the losses are reported.
    pub(crate) warnings: &'a mut Vec<Warning>,
}

/// Rewrites a chapter by the rules of "Assembling the book" in the docs.
pub(crate) fn rewrite(text: &str, syntax: &Syntax, scan: &Scan, rules: Rules<'_>) -> String {
    let mut rewriter = Rewriter {
        text,
        scan,
        rules,
        edits: Vec::new(),
        dropped_definitions: HashSet::new(),
        kept_marks: HashSet::new(),
        reported: HashSet::new(),
    };
    for definition in &syntax.definitions {
        rewriter.definition(definition);
    }
    for span in &syntax.spans {
        rewriter.span(span);
    }
    rewriter.finish()
}

struct Rewriter<'text, 'rules> {
    text: &'text str,
    scan: &'text Scan,
    rules: Rules<'rules>,
    /// What is replaced, and with what.
    edits: Vec<(Range<usize>, String)>,
    /// The identifiers of the definitions that were removed.
    dropped_definitions: HashSet<String>,
    /// The marks of this chapter that are kept: the first of a name.
    kept_marks: HashSet<String>,
    /// The kinds of markup already reported for this chapter.
    reported: HashSet<String>,
}

impl Rewriter<'_, '_> {
    fn warn(&mut self, kind: WarningKind) {
        self.rules
            .warnings
            .push(Warning::new(kind, self.rules.location));
    }

    fn replace(&mut self, range: Range<usize>, with: impl Into<String>) {
        self.edits.push((range, with.into()));
    }

    /// Removes a block. The empty line after it goes too, when the block
    /// has its lines to itself.
    fn remove_block(&mut self, range: Range<usize>) {
        let before = &self.text[..range.start];
        let alone = before.is_empty() || before.ends_with('\n');
        let after = &self.text[range.end..];
        let line_ends = if alone {
            after
                .bytes()
                .take(2)
                .take_while(|&byte| byte == b'\n')
                .count()
        } else {
            0
        };
        self.replace(range.start..range.end + line_ends, "");
    }

    /// Rewrites a link reference definition, and remembers it when it is
    /// removed. Every definition is rewritten before anything that refers
    /// to one.
    fn definition(&mut self, definition: &Definition) {
        let range = definition.range.clone();
        let kept = match mark_name(definition) {
            // A name marks one line: the first that carries it.
            Some(name) => (self.rules.mark)(&name)
                .filter(|_| self.kept_marks.insert(name))
                .map(|name| md::definition(&name)),
            None => self.destination_of(definition).map(|destination| {
                let raw = &self.text[range.clone()];
                let head = raw.find("]:").map_or(raw, |end| &raw[..end + 2]);
                let tail = md::target(&destination, definition.title.as_deref());
                // The target is written without the brackets of a link.
                format!("{head} {}", &tail[1..tail.len() - 1])
            }),
        };
        if let Some(line) = kept {
            self.replace(range, line);
        } else {
            self.dropped_definitions
                .insert(definition.identifier.clone());
            self.remove_block(range);
        }
    }

    /// The new destination of a definition that is not a mark; `None` when
    /// it leads nowhere.
    fn destination_of(&mut self, definition: &Definition) -> Option<String> {
        let url = definition.url.as_str();
        if self.scan.image_definitions.contains(&definition.identifier) {
            let path = (self.rules.picture)(url);
            if path.is_none() {
                self.warn(WarningKind::PictureDropped(url.to_owned()));
            }
            return path.map(|path| md::encoded_path(&path));
        }
        match (self.rules.link)(url) {
            Fate::Keep => Some(url.to_owned()),
            Fate::Replace(destination) => Some(destination),
            Fate::Drop => {
                self.warn(WarningKind::LinkDropped(url.to_owned()));
                None
            }
        }
    }

    fn span(&mut self, span: &Span) {
        match span {
            Span::Html { range, context } => self.html(range.clone(), *context),
            Span::Image {
                range,
                alt,
                url,
                title,
            } => {
                let picture = (self.rules.picture)(url);
                self.picture(range.clone(), alt, url, picture, title.as_deref());
            }
            Span::ImageReference {
                range,
                alt,
                identifier,
            } if self.dropped_definitions.contains(identifier) => {
                self.replace(range.clone(), md::escape(alt).replace('\n', " "));
            }
            Span::Link {
                range,
                inner_end,
                url,
                title,
            } => {
                let fate = (self.rules.link)(url);
                self.link(range, *inner_end, url, fate, title.as_deref());
            }
            Span::LinkReference {
                range,
                inner_end,
                identifier,
            } if self.dropped_definitions.contains(identifier) => {
                self.replace(range.start..range.start + 1, "");
                self.replace(*inner_end..range.end, "");
            }
            _ => {}
        }
    }

    /// Raw HTML: a line break becomes one of Markdown, anything else goes.
    fn html(&mut self, range: Range<usize>, context: Context) {
        let name = tag_name(&self.text[range.clone()]);
        if name == "br" && context != Context::Block {
            let after = &self.text[range.end..];
            let ends_paragraph = after.is_empty() || after == "\n" || after.starts_with("\n\n");
            let with = match context {
                Context::Line => " ",
                _ if ends_paragraph => "",
                _ if after.starts_with('\n') => "\\",
                _ => "\\\n",
            };
            self.replace(range, with);
            return;
        }
        if context == Context::Block {
            self.remove_block(range);
        } else {
            self.replace(range, "");
        }
        if self.reported.insert(name.clone()) {
            self.warn(WarningKind::MarkupDropped(name));
        }
    }

    /// A picture gets its path in the book, or becomes its alternative text.
    fn picture(
        &mut self,
        range: Range<usize>,
        alt: &str,
        url: &str,
        path: Option<String>,
        title: Option<&str>,
    ) {
        if let Some(path) = path {
            self.replace(range, md::image(alt, &md::encoded_path(&path), title));
        } else {
            self.replace(range, md::escape(alt).replace('\n', " "));
            self.warn(WarningKind::PictureDropped(url.to_owned()));
        }
    }

    /// A link gets its new destination, or becomes its text.
    fn link(
        &mut self,
        range: &Range<usize>,
        inner_end: usize,
        url: &str,
        fate: Fate,
        title: Option<&str>,
    ) {
        let tail = self.text.get(inner_end..range.end).unwrap_or_default();
        // Anything else is an address written out, which is its own text.
        let bracketed = self.text[range.clone()].starts_with('[') && tail.starts_with("](");
        match fate {
            Fate::Replace(destination) if bracketed => {
                let target = md::target(&destination, title);
                self.replace(inner_end..range.end, format!("]{target}"));
            }
            Fate::Keep | Fate::Replace(_) => {}
            Fate::Drop => {
                self.warn(WarningKind::LinkDropped(url.to_owned()));
                if bracketed {
                    self.replace(range.start..range.start + 1, "");
                    self.replace(inner_end..range.end, "");
                } else {
                    self.replace(range.clone(), md::escape(url));
                }
            }
        }
    }

    /// Applies the edits, from the start of the text to its end.
    fn finish(mut self) -> String {
        self.edits.sort_by_key(|(range, _)| range.start);
        let mut out = String::with_capacity(self.text.len());
        let mut at = 0;
        for (range, with) in &self.edits {
            // An edit inside one already applied has nothing left to change.
            if range.start < at {
                continue;
            }
            out.push_str(&self.text[at..range.start]);
            out.push_str(with);
            at = range.end;
        }
        out.push_str(&self.text[at..]);
        out
    }
}

/// The name of the element a piece of raw HTML opens or closes.
fn tag_name(html: &str) -> String {
    let inside = html.trim_start().trim_start_matches('<');
    if inside.starts_with("!--") {
        return "comment".to_owned();
    }
    let name: String = inside
        .trim_start_matches('/')
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    if name.is_empty() {
        "html".to_owned()
    } else {
        name.to_ascii_lowercase()
    }
}
