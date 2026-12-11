//! What the converter reads from the Markdown of a section: its top-level
//! blocks, its link reference definitions, and the links, pictures, raw
//! HTML and references in it, each with its place in the text.
//!
//! Two parsers can read it. `pulldown-cmark` reads almost every text, many
//! times faster than `markdown`. `markdown` implements the whole dialect of
//! RFC 0001 and is what `mbook` checks a book with; it reads a text that
//! `pulldown-cmark` cannot be trusted with:
//!
//! - **A definition it does not report.** `pulldown-cmark` keeps the first
//!   definition of a label and drops a second one without a trace. A text
//!   in which anything but whitespace, the markers of containers and the
//!   backslashes of escapes is left over between what it reports goes to
//!   `markdown`.
//! - **A label that is not plain.** A label with a backslash, an entity or a
//!   line break is read by `markdown` after its escapes are processed;
//!   `pulldown-cmark` gives only the label as written.
//! - **An extended autolink with the `xmpp:` scheme.** GFM turns bare
//!   `xmpp:` text into a link, whose scheme the book does not allow;
//!   `pulldown-cmark` has no extended autolinks and leaves it as text. The
//!   other extended autolinks (`http:`, `https:`, `www.`, `mailto:` and
//!   e-mail addresses) lead out of the book and are kept as they are, so
//!   neither parser lists them.
//! - **Blocks that run into each other.** The two parsers read some lines
//!   that follow a block without an empty line differently: a table that
//!   starts right after a line of text or ends right before one, a line
//!   starting with `|` inside a paragraph, a row of a table without a `|`, a line of a top-level paragraph indented as code,
//!   and a definition right after a line of a block quote or a list without
//!   a marker of its own. The Markdown the converter writes has an empty
//!   line between blocks.
//!
//! Both give the same [`Syntax`], with the places `markdown` reports. The
//! tests compare the two on texts put together from many kinds of blocks.

use markdown::mdast::Node;
use markdown::{ParseOptions, to_mdast};
use pulldown_cmark::{CodeBlockKind, CowStr, Event, LinkType, Options, Parser, Tag, TagEnd};
use std::ops::Range;

/// What the converter reads from a text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Syntax {
    /// The top-level blocks, definitions included, in order.
    pub(crate) blocks: Vec<Block>,
    /// Every link reference definition, in order, also a second one of a
    /// label.
    pub(crate) definitions: Vec<Definition>,
    /// Links, pictures, raw HTML and references, in order. Nothing inside
    /// the description of a picture is listed: it is the picture's `alt`.
    pub(crate) spans: Vec<Span>,
    /// The text of the first heading of level 1 that has any.
    pub(crate) heading: Option<String>,
}

/// One top-level block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Block {
    /// From its first byte, any indentation included, to its last byte
    /// before the line feeds that end it.
    pub(crate) range: Range<usize>,
    pub(crate) kind: BlockKind,
}

/// What a top-level block is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BlockKind {
    /// A heading of this level.
    Heading(u8),
    /// A link reference definition, by its identifier.
    Definition(String),
    /// The definition of a footnote, by its identifier.
    FootnoteDefinition(String),
    /// Anything else.
    Other,
}

/// A link reference definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Definition {
    pub(crate) range: Range<usize>,
    /// The label after escapes and entities were processed.
    pub(crate) label: String,
    /// The label as references match it: case folded, whitespace collapsed.
    pub(crate) identifier: String,
    pub(crate) url: String,
    /// The title; `None` when it is missing or empty.
    pub(crate) title: Option<String>,
}

/// Something in the text that the converter may change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Span {
    /// Raw HTML: a block, or one tag inside text.
    Html {
        range: Range<usize>,
        context: Context,
    },
    /// A picture with its destination written in it.
    Image {
        range: Range<usize>,
        alt: String,
        url: String,
        title: Option<String>,
    },
    /// A picture whose destination is in a definition.
    ImageReference {
        range: Range<usize>,
        alt: String,
        identifier: String,
    },
    /// A link with its destination written in it, an autolink included.
    Link {
        range: Range<usize>,
        /// The end of its text.
        inner_end: usize,
        url: String,
        title: Option<String>,
    },
    /// A link whose destination is in a definition.
    LinkReference {
        range: Range<usize>,
        /// The end of its text.
        inner_end: usize,
        identifier: String,
    },
    /// A reference to a footnote.
    FootnoteReference { start: usize, identifier: String },
}

impl Span {
    /// Where it starts.
    fn start(&self) -> usize {
        match self {
            Self::Html { range, .. }
            | Self::Image { range, .. }
            | Self::ImageReference { range, .. }
            | Self::Link { range, .. }
            | Self::LinkReference { range, .. } => range.start,
            Self::FootnoteReference { start, .. } => *start,
        }
    }
}

/// Where raw HTML stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Context {
    /// Between blocks.
    Block,
    /// Inside a paragraph, where a line may be broken.
    Inline,
    /// Inside a heading or a cell of a table, which are one line.
    Line,
}

/// Reads a text as the dialect of RFC 0001.
pub(crate) fn parse(text: &str) -> Syntax {
    fast(text).unwrap_or_else(|| exact(text))
}

/// The identifier of a label, as `markdown` 1.0 makes it, so that both
/// parsers give the same: runs of whitespace become one space and the case
/// is folded. A space is left out where the label starts with its first
/// word, `b c` gives `bc`; `markdown` matches references the same way.
fn identifier(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut in_whitespace = true;
    let mut start = 0;
    for (index, byte) in label.bytes().enumerate() {
        if matches!(byte, b'\t' | b'\n' | b'\r' | b' ') {
            if !in_whitespace {
                out.push_str(&label[start..index]);
                in_whitespace = true;
            }
        } else if in_whitespace {
            if start != 0 {
                out.push(' ');
            }
            start = index;
            in_whitespace = false;
        }
    }
    if !in_whitespace {
        out.push_str(&label[start..]);
    }
    out.to_lowercase().to_uppercase().to_lowercase()
}

/// A title as the converter keeps it: an empty one is none.
fn title(title: Option<String>) -> Option<String> {
    title.filter(|title| !title.is_empty())
}

/// A range without the line feeds that end it.
fn without_line_feeds(text: &str, range: Range<usize>) -> Range<usize> {
    let kept = text
        .get(range.clone())
        .map_or(0, |slice| slice.trim_end_matches('\n').len());
    range.start..range.start + kept
}

/// A range that starts at the start of its line when only spaces and tabs
/// stand in front of it there: `markdown` counts the indentation of a block
/// as a part of it.
fn with_indentation(text: &str, range: Range<usize>) -> Range<usize> {
    let before = text.get(..range.start).unwrap_or_default();
    let line = before.rfind('\n').map_or(0, |at| at + 1);
    if before[line..]
        .bytes()
        .all(|byte| byte == b' ' || byte == b'\t')
    {
        line..range.end
    } else {
        range
    }
}

/// Reads a text with `markdown`.
fn exact(text: &str) -> Syntax {
    // Parsing fails only for MDX syntax, which the dialect does not enable.
    to_mdast(text, &ParseOptions::gfm())
        .map_or_else(|_| Syntax::default(), |root| from_tree(text, &root))
}

/// What the tree of `markdown` holds.
fn from_tree(text: &str, root: &Node) -> Syntax {
    let mut syntax = Syntax::default();
    for child in root.children().map(Vec::as_slice).unwrap_or_default() {
        let kind = match child {
            Node::Heading(heading) => BlockKind::Heading(heading.depth),
            Node::Definition(definition) => BlockKind::Definition(definition.identifier.clone()),
            Node::FootnoteDefinition(note) => {
                BlockKind::FootnoteDefinition(note.identifier.clone())
            }
            _ => BlockKind::Other,
        };
        syntax.blocks.push(Block {
            range: without_line_feeds(text, range_of(child)),
            kind,
        });
    }
    visit(text, root, Context::Block, &mut syntax);
    syntax
}

/// Lists what a node of `markdown` holds, in the order of the text.
fn visit(text: &str, node: &Node, context: Context, syntax: &mut Syntax) {
    let range = range_of(node);
    let inside = match node {
        Node::Paragraph(_) | Node::Emphasis(_) | Node::Strong(_) | Node::Delete(_)
            if context != Context::Line =>
        {
            Context::Inline
        }
        Node::Heading(_) | Node::TableCell(_) => Context::Line,
        Node::Root(_)
        | Node::Blockquote(_)
        | Node::List(_)
        | Node::ListItem(_)
        | Node::FootnoteDefinition(_)
        | Node::Table(_)
        | Node::TableRow(_) => Context::Block,
        _ => context,
    };
    let inner_end =
        |children: &[Node]| children.last().map_or(range.start + 1, |c| range_of(c).end);
    match node {
        Node::Definition(definition) => syntax.definitions.push(Definition {
            range: range.clone(),
            label: definition.label.clone().unwrap_or_default(),
            identifier: definition.identifier.clone(),
            url: definition.url.clone(),
            title: title(definition.title.clone()),
        }),
        Node::Heading(heading) if heading.depth == 1 && syntax.heading.is_none() => {
            let mut text = String::new();
            plain_text(node, &mut text);
            syntax.heading = Some(text).filter(|text| !text.trim().is_empty());
        }
        Node::Html(_) => syntax.spans.push(Span::Html {
            range: range.clone(),
            context,
        }),
        Node::Image(image) => syntax.spans.push(Span::Image {
            range: range.clone(),
            alt: image.alt.clone(),
            url: image.url.clone(),
            title: title(image.title.clone()),
        }),
        Node::ImageReference(image) => syntax.spans.push(Span::ImageReference {
            range: range.clone(),
            alt: image.alt.clone(),
            identifier: image.identifier.clone(),
        }),
        // A bare address that leads out of the book is kept as it is; see
        // the module documentation.
        Node::Link(link) if is_kept_literal(&link.url, &text[range.clone()]) => {}
        Node::Link(link) => syntax.spans.push(Span::Link {
            range: range.clone(),
            inner_end: inner_end(&link.children),
            url: link.url.clone(),
            title: title(link.title.clone()),
        }),
        Node::LinkReference(link) => syntax.spans.push(Span::LinkReference {
            range: range.clone(),
            inner_end: inner_end(&link.children),
            identifier: link.identifier.clone(),
        }),
        Node::FootnoteReference(reference) => syntax.spans.push(Span::FootnoteReference {
            start: range.start,
            identifier: reference.identifier.clone(),
        }),
        _ => {}
    }
    for child in node.children().map(Vec::as_slice).unwrap_or_default() {
        visit(text, child, inside, syntax);
    }
}

/// Tells whether a link is a bare address, an extended autolink of GFM,
/// that leads out of the book: one that is kept as it is.
fn is_kept_literal(url: &str, source: &str) -> bool {
    let scheme = url.split_once(':').map_or("", |(scheme, _)| scheme);
    !source.starts_with(['[', '<'])
        && ["http", "https", "mailto"]
            .iter()
            .any(|kept| scheme.eq_ignore_ascii_case(kept))
}

/// Appends the text of a node without its markup.
fn plain_text(node: &Node, out: &mut String) {
    match node {
        Node::Text(text) => out.push_str(&text.value),
        Node::InlineCode(code) => out.push_str(&code.value),
        other => {
            for child in other.children().map(Vec::as_slice).unwrap_or_default() {
                plain_text(child, out);
            }
        }
    }
}

/// The part of the text a node of `markdown` covers.
fn range_of(node: &Node) -> Range<usize> {
    node.position()
        .map_or(0..0, |position| position.start.offset..position.end.offset)
}

/// An element of `pulldown-cmark` that is open while its events are read.
enum Open {
    /// A block quote, a list, an item or the definition of a footnote: what
    /// stands directly in it is a block of its own.
    Container,
    /// A heading or a cell of a table.
    Line { level: Option<u8>, text: String },
    /// A link, until its end is known.
    Link {
        range: Range<usize>,
        inner_end: usize,
        target: Target,
    },
    /// A picture, whose content is its description.
    Image { range: Range<usize>, target: Target },
    /// Anything else: a paragraph, emphasis, a table and its rows.
    Other,
}

/// Reads a text with `pulldown-cmark`; `None` when `markdown` must read it.
fn fast(text: &str) -> Option<Syntax> {
    if has_xmpp(text) {
        return None;
    }
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS;
    let parser = Parser::new_ext(text, options).into_offset_iter();
    let mut reader = Reader {
        text,
        syntax: Syntax::default(),
        covered: Vec::new(),
        stack: Vec::new(),
        nests: Vec::new(),
        list_end: 0,
        table_start: 0,
        alt: String::new(),
        block_start: 0,
        fenced: false,
        images: 0,
    };
    for (_, definition) in parser.reference_definitions().iter() {
        let label = raw_label(text, definition.span.start)?;
        let range = definition.span.clone();
        reader.covered.push(range.clone());
        reader.syntax.definitions.push(Definition {
            identifier: identifier(label),
            label: label.to_owned(),
            range,
            url: definition.dest.to_string(),
            title: title(definition.title.as_ref().map(ToString::to_string)),
        });
    }
    reader
        .syntax
        .definitions
        .sort_by_key(|definition| definition.range.start);
    for (event, range) in parser {
        reader.event(event, range)?;
    }
    if !all_reported(text, reader.covered) {
        return None;
    }
    let mut syntax = reader.syntax;
    add_definition_blocks(text, &reader.nests, &mut syntax)?;
    Some(syntax)
}

/// What is known while the events of `pulldown-cmark` are read.
struct Reader<'t> {
    text: &'t str,
    syntax: Syntax,
    /// The places of what was reported, to find what was not.
    covered: Vec<Range<usize>>,
    /// The elements that are open.
    stack: Vec<Open>,
    /// The places of the items, block quotes and definitions of footnotes,
    /// in which a definition is not at the top level.
    nests: Vec<Range<usize>>,
    /// Where the last item of the top-level list that is open ends.
    /// `pulldown-cmark` lets the list run on over the definitions that
    /// follow it after empty lines, although its items end before them.
    list_end: usize,
    /// Where the table that is open starts.
    table_start: usize,
    /// The description of the outermost picture that is open.
    alt: String,
    /// Where the top-level block that is open starts.
    block_start: usize,
    /// Whether that block is a fenced code block.
    fenced: bool,
    /// How many pictures are open, one inside another.
    images: usize,
}

impl Reader<'_> {
    /// Reads one event; `None` when `markdown` must read the text.
    fn event(&mut self, event: Event<'_>, range: Range<usize>) -> Option<()> {
        self.cover(&event, &range);
        if self.stack.is_empty() && !matches!(event, Event::End(_)) {
            self.block_start = range.start;
            self.fenced = matches!(
                event,
                Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(_)))
            );
        }
        // The text of the open link reaches past what is inside it.
        if !matches!(event, Event::End(TagEnd::Link))
            && let Some(Open::Link { inner_end, .. }) = self
                .stack
                .iter_mut()
                .rev()
                .find(|open| matches!(open, Open::Link { .. }))
        {
            *inner_end = (*inner_end).max(range.end);
        }
        match event {
            Event::Start(tag) => {
                if matches!(
                    tag,
                    Tag::BlockQuote(_) | Tag::Item | Tag::FootnoteDefinition(_)
                ) {
                    self.nests.push(range.clone());
                }
                if matches!(tag, Tag::Table(_)) {
                    // A table right after a line of text: see `close`.
                    if !blank_line_before(self.text, range.start) {
                        return None;
                    }
                    self.table_start = range.start;
                }
                // In a tight item, text stands without a paragraph, and a
                // definition is no event at all.
                if matches!(
                    tag,
                    Tag::Paragraph
                        | Tag::Heading { .. }
                        | Tag::Item
                        | Tag::BlockQuote(_)
                        | Tag::FootnoteDefinition(_)
                ) && has_table_line(self.text.get(range.clone()).unwrap_or_default())
                {
                    return None;
                }
                let open = self.open(tag, &range);
                self.stack.push(open);
            }
            Event::End(end) => self.close(end, range.end)?,
            Event::Text(value) | Event::Code(value) => self.push_text(&value),
            Event::SoftBreak => self.push_text("\n"),
            Event::InlineHtml(value) => {
                self.push_alt(&value);
                if self.images == 0 {
                    let line = self
                        .stack
                        .iter()
                        .any(|open| matches!(open, Open::Line { .. }));
                    let context = if line { Context::Line } else { Context::Inline };
                    self.syntax.spans.push(Span::Html { range, context });
                }
            }
            Event::FootnoteReference(label) if self.images == 0 => {
                self.syntax.spans.push(Span::FootnoteReference {
                    start: range.start,
                    identifier: identifier(&label),
                });
            }
            Event::Rule if self.stack.is_empty() => {
                let range = with_indentation(self.text, without_line_feeds(self.text, range));
                self.syntax.blocks.push(Block {
                    range,
                    kind: BlockKind::Other,
                });
            }
            _ => {}
        }
        Some(())
    }

    /// Notes the place of what stands directly in a container as reported.
    fn cover(&mut self, event: &Event<'_>, range: &Range<usize>) {
        let in_container = self
            .stack
            .last()
            .is_none_or(|open| matches!(open, Open::Container));
        if !in_container || matches!(event, Event::End(_)) {
            return;
        }
        if let Event::Start(Tag::FootnoteDefinition(_)) = event {
            // Its label and colon, which are no block of their own.
            let label = self.text.get(range.clone()).and_then(|s| s.find("]:"));
            self.covered
                .push(range.start..range.start + label.map_or(0, |at| at + 2));
        } else if !is_container(event) {
            self.covered.push(range.clone());
        }
    }

    /// The element an event opens.
    fn open(&mut self, tag: Tag<'_>, range: &Range<usize>) -> Open {
        match tag {
            Tag::BlockQuote(_) | Tag::List(_) | Tag::Item | Tag::FootnoteDefinition(_) => {
                Open::Container
            }
            Tag::Heading { level, .. } => Open::Line {
                level: u8::try_from(level as usize).ok(),
                text: String::new(),
            },
            Tag::TableCell => Open::Line {
                level: None,
                text: String::new(),
            },
            Tag::Link {
                link_type,
                dest_url,
                title: link_title,
                id,
            } => {
                let range = with_collapsed(self.text, link_type, range.clone());
                Open::Link {
                    inner_end: range.start + 1,
                    range,
                    target: target(link_type, &dest_url, &link_title, &id),
                }
            }
            Tag::Image {
                link_type,
                dest_url,
                title: link_title,
                id,
            } => {
                self.images += 1;
                if self.images == 1 {
                    self.alt.clear();
                }
                Open::Image {
                    range: with_collapsed(self.text, link_type, range.clone()),
                    target: target(link_type, &dest_url, &link_title, &id),
                }
            }
            Tag::HtmlBlock if self.images == 0 => {
                let mut range = without_line_feeds(self.text, range.clone());
                if self.stack.is_empty() {
                    range = with_indentation(self.text, range);
                }
                self.syntax.spans.push(Span::Html {
                    range,
                    context: Context::Block,
                });
                Open::Other
            }
            _ => Open::Other,
        }
    }

    /// Closes the element that is open last; `end` is where it ends.
    fn close(&mut self, tag: TagEnd, end: usize) -> Option<()> {
        let mut end = end;
        match self.stack.pop() {
            Some(Open::Line {
                level: Some(1),
                text,
            }) if self.syntax.heading.is_none() && !text.trim().is_empty() => {
                self.syntax.heading = Some(text);
            }
            Some(Open::Link {
                range,
                inner_end,
                target,
            }) if self.images == 0 => {
                let span = match target {
                    Target::Written { url, title } => Span::Link {
                        range,
                        inner_end,
                        url,
                        title,
                    },
                    Target::Defined(identifier) => Span::LinkReference {
                        range,
                        inner_end,
                        identifier,
                    },
                };
                insert(&mut self.syntax.spans, span);
            }
            Some(Open::Image { range, target }) => {
                self.images -= 1;
                if self.images == 0 {
                    let alt = std::mem::take(&mut self.alt);
                    let span = match target {
                        Target::Written { url, title } => Span::Image {
                            range,
                            alt,
                            url,
                            title,
                        },
                        Target::Defined(identifier) => Span::ImageReference {
                            range,
                            alt,
                            identifier,
                        },
                    };
                    insert(&mut self.syntax.spans, span);
                }
            }
            _ => {}
        }
        // Where a table ends without an empty line, or has a row without a
        // `|`, the two parsers do not agree on what follows its head.
        if tag == TagEnd::Table {
            let table = self.text.get(self.table_start..end).unwrap_or_default();
            if !blank_line_at(self.text, end) || table.lines().any(|row| !row.contains('|')) {
                return None;
            }
        }
        // A line of a top-level paragraph, or of a setext heading, indented
        // as code: `markdown` reads it as code where the paragraph follows a
        // list.
        if matches!(tag, TagEnd::Paragraph | TagEnd::Heading(_)) && self.stack.is_empty() {
            let paragraph = self.text.get(self.block_start..end).unwrap_or_default();
            let indented = |line: &str| line.starts_with("    ") || line.starts_with('\t');
            if paragraph.lines().skip(1).any(indented) {
                return None;
            }
        }
        if tag == TagEnd::Item && self.stack.len() == 1 {
            self.list_end = end;
        }
        if self.stack.is_empty() {
            if matches!(tag, TagEnd::List(_)) {
                end = self.list_end;
            }
            let range = without_line_feeds(self.text, self.block_start..end);
            let kind = match tag {
                TagEnd::Heading(level) => {
                    BlockKind::Heading(u8::try_from(level as usize).unwrap_or(0))
                }
                TagEnd::FootnoteDefinition => {
                    let label = self.text.get(range.clone()).and_then(footnote_label)?;
                    BlockKind::FootnoteDefinition(identifier(label))
                }
                _ => BlockKind::Other,
            };
            // `markdown` starts a fenced code block at its fence.
            let range = if self.fenced {
                range
            } else {
                with_indentation(self.text, range)
            };
            self.syntax.blocks.push(Block { range, kind });
        }
        Some(())
    }

    /// Text inside the open elements: the description of the picture that
    /// is read, or else the text of a heading.
    fn push_text(&mut self, value: &str) {
        if self.images > 0 {
            self.push_alt(value);
        } else if let Some(Open::Line { text, .. }) = self
            .stack
            .iter_mut()
            .rev()
            .find(|open| matches!(open, Open::Line { .. }))
        {
            text.push_str(value);
        }
    }

    /// Text of the description of a picture; that of a picture inside it is
    /// not.
    fn push_alt(&mut self, value: &str) {
        if self.images == 1 {
            self.alt.push_str(value);
        }
    }
}

/// Tells whether an event opens a container, in which blocks stand.
fn is_container(event: &Event<'_>) -> bool {
    matches!(
        event,
        Event::Start(Tag::BlockQuote(_) | Tag::List(_) | Tag::Item | Tag::FootnoteDefinition(_))
    )
}

/// Where a link or a picture leads.
enum Target {
    /// To the destination written in it.
    Written { url: String, title: Option<String> },
    /// To that of the definition with this identifier.
    Defined(String),
}

fn target(link_type: LinkType, url: &CowStr<'_>, link_title: &CowStr<'_>, id: &str) -> Target {
    match link_type {
        LinkType::Reference
        | LinkType::ReferenceUnknown
        | LinkType::Collapsed
        | LinkType::CollapsedUnknown
        | LinkType::Shortcut
        | LinkType::ShortcutUnknown => Target::Defined(identifier(id)),
        // `markdown` gives an e-mail address in angle brackets its scheme.
        LinkType::Email => Target::Written {
            url: format!("mailto:{url}"),
            title: None,
        },
        _ => Target::Written {
            url: url.to_string(),
            title: title(Some(link_title.to_string())),
        },
    }
}

/// `pulldown-cmark` ends a collapsed reference, `[text][]`, before its `[]`.
fn with_collapsed(text: &str, link_type: LinkType, range: Range<usize>) -> Range<usize> {
    let collapsed = matches!(link_type, LinkType::Collapsed | LinkType::CollapsedUnknown);
    if collapsed
        && text
            .get(range.end..)
            .is_some_and(|rest| rest.starts_with("[]"))
    {
        range.start..range.end + 2
    } else {
        range
    }
}

/// Puts a span that ends now in its place by its start: in front of what
/// was found inside it.
fn insert(spans: &mut Vec<Span>, span: Span) {
    let start = span.start();
    let at = spans
        .iter()
        .rposition(|other| other.start() < start)
        .map_or(0, |index| index + 1);
    spans.insert(at, span);
}

/// The label of a definition that starts at `start`, as written; `None` when
/// it is not plain, so that `markdown` must read it.
fn raw_label(text: &str, start: usize) -> Option<&str> {
    let rest = text.get(start..)?.strip_prefix('[')?;
    let label = &rest[..rest.find(']')?];
    let plain = !label.contains(['\\', '&', '\n', '\r']);
    plain.then_some(label)
}

/// The label of the definition of a footnote, from the text of its block.
fn footnote_label(block: &str) -> Option<&str> {
    let label = block.strip_prefix("[^")?;
    let label = &label[..label.find("]:")?];
    (!label.contains(['\\', '&', '\n', '\r'])).then_some(label)
}

/// Tells whether the line in front of the one that holds `at` has nothing
/// but the markers of containers and whitespace, or there is none.
fn blank_line_before(text: &str, at: usize) -> bool {
    let line = text[..at].rfind('\n');
    line.is_none_or(|end| {
        let start = text[..end].rfind('\n').map_or(0, |at| at + 1);
        text[start..end]
            .bytes()
            .all(|byte| b" \t\r>".contains(&byte))
    })
}

/// Tells whether a line of a block that may start a table, one that starts
/// with `|`, follows a line of text of the block directly.
fn has_table_line(block: &str) -> bool {
    let lines = block
        .lines()
        .map(|line| line.trim_start_matches([' ', '\t', '>']));
    lines.clone().zip(lines.skip(1)).any(|(previous, line)| {
        line.starts_with('|') && !previous.is_empty() && !previous.starts_with('|')
    })
}

/// Tells whether a text has the scheme `xmpp:` anywhere.
fn has_xmpp(text: &str) -> bool {
    text.match_indices(':').any(|(at, _)| {
        at >= 4
            && text
                .as_bytes()
                .get(at - 4..at)
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case(b"xmpp"))
    })
}

/// Tells whether nothing but the markers of containers, whitespace and the
/// backslashes of escapes is left between what `pulldown-cmark` reported.
fn all_reported(text: &str, mut covered: Vec<Range<usize>>) -> bool {
    covered.sort_by_key(|range| range.start);
    let bytes = text.as_bytes();
    let mut at = 0;
    for range in covered
        .iter()
        .chain(std::iter::once(&(bytes.len()..bytes.len())))
    {
        if range.start > at {
            let gap = bytes.get(at..range.start).unwrap_or_default();
            // `pulldown-cmark` starts escaped text after its backslash. A
            // definition it did not report starts with a `[` of its own.
            let marker = |byte: &u8| b" \t\n\r>-*+.)\\".contains(byte) || byte.is_ascii_digit();
            if !gap.iter().all(marker) {
                return false;
            }
        }
        at = at.max(range.end);
    }
    true
}

/// Adds the definitions that stand at the top level to the blocks, in
/// order. Such a definition starts with its indentation, like any block at
/// the top level; `markdown` counts it as a part of it.
///
/// `None` when a definition directly follows a line of a block quote or a
/// list, with no marker of its own in front of it: the two parsers do not
/// agree on where a lazy line of that block starts.
fn add_definition_blocks(text: &str, nests: &[Range<usize>], syntax: &mut Syntax) -> Option<()> {
    let nested = |at: usize| nests.iter().any(|range| range.contains(&at));
    for definition in &mut syntax.definitions {
        let start = definition.range.start;
        let line = text[..start].rfind('\n').unwrap_or(0);
        let previous = text[..line].rfind('\n').map_or(0, |at| at + 1);
        let unmarked = text[line..start].trim().is_empty();
        if line > 0 && unmarked && !text[previous..line].trim().is_empty() && nested(previous) {
            return None;
        }
        if nested(start) {
            continue;
        }
        definition.range = with_indentation(text, definition.range.clone());
        let at = syntax
            .blocks
            .iter()
            .position(|block| block.range.start > start)
            .unwrap_or(syntax.blocks.len());
        syntax.blocks.insert(
            at,
            Block {
                range: definition.range.clone(),
                kind: BlockKind::Definition(definition.identifier.clone()),
            },
        );
    }
    Some(())
}

/// Tells whether the text at `at` is at its end or on a line with nothing
/// but the markers of containers and whitespace.
fn blank_line_at(text: &str, at: usize) -> bool {
    let rest = text.get(at..).unwrap_or_default();
    let line = rest.split('\n').next().unwrap_or_default();
    line.bytes().all(|byte| b" \t\r>".contains(&byte))
}

#[cfg(test)]
mod tests {
    use super::{exact, fast, identifier, parse, with_indentation};

    /// Texts on which both parsers must agree.
    const AGREED: &[&str] = &[
        "",
        "# Head *x*\n\nText.\n",
        "  # x\n\n   - a\n\n  > q\n\n    code\n\n  <div>\n  </div>\n\n  ***\n",
        "  | a |\n  |---|\n\n  [x]: y\n\n  [^n]: z\n\n  Setext\n  ===\n\n ```\n f\n ```\n",
        "[a]: #a\n[b c]:  <u v> \"T\"\n\nPara [l][b c] and [b c][] and [b c] ![im *g*](p.png) <br> www.x.com\nnext line  \n",
        "<div>\nhtml\n</div>\n\n\n> [q]: #q\n> <p>x</p>\n\n- item <b>x</b>\n- [ ] task\n",
        "| a | b |\n|---|---|\n| <br> | c |\n\nNote[^n].\n\n[^n]: The note\n    more.\n",
        "Auto <https://x.y> <a@b.co> and https://bare.example\n",
        "[![inner](a.png)](b.md) ![outer ![in](x.png) `code`](y.png \"t\")\n",
        "# One ![pic](p.png) `c` [^n]\n\n# Two\n\n[^n]: x\n",
        "- a\n\n  <div>\n  x\n  </div>\n\n- b\n",
        "- a\n\n  [x]: #x\n  more\n\n> <p>\n>  [y]: #y\n\n  [z]: #z\n",
        "1. [link](a.md)\n2. text\\\n   more \\*not\\*\n",
        "Text <!-- note --> more.\n\n<!-- block -->\n\nEnd.\n",
        "[link](a.md \"\") ![pic](b.png '')\n",
        "![a\nb](p.png)\n",
        "![a <b>bold</b>](p.png) # not a heading\n",
    ];

    #[test]
    fn both_parsers_read_the_same() {
        for text in AGREED {
            assert_eq!(fast(text).as_ref(), Some(&exact(text)), "{text:?}");
        }
    }

    /// Pieces of Markdown that texts are put together from.
    const PIECES: &[&str] = &[
        "# Head\n",
        "Setext\n===\n",
        "## *Two* `code` [l](a.md)\n",
        "Plain text.\n",
        "Text with [a link](b.md#x \"T\") and ![pic](p.png).\n",
        "[ref] and [full][ref] and [ref][] and ![p][ref]\n",
        "[ref]: c.md\n",
        "[mark]: #mark\n",
        "  [ind]: #ind\n",
        "<div>\nraw\n</div>\n",
        "  <p>indented</p>\n",
        "Inline <br> and <b>bold</b> <!-- c -->\n",
        "> Quote [q](q.md)\n> <i>x</i>\n",
        "> [qd]: #qd\n",
        "- item\n- [ ] task <br>\n",
        "1. one\n\n   [ld]: #ld\n\n2. two\n",
        "- a\n\n  <div>\n  in list\n  </div>\n",
        "| a | b |\n|---|---|\n| <br> | [c](c.md) |\n",
        "Note[^n] here.\n",
        "[^n]: The note with [x](x.md).\n",
        "    indented code [no](link)\n",
        "```\nfenced [no](link)\n```\n",
        " ```\n one space\n ```\n",
        "***\n",
        "Escaped \\*not\\* and \\[x\\]\n",
        "Break\\\nhere\n",
        "Auto <https://a.b> <a@b.co> https://bare.example www.example.org\n",
        "[![inner](i.png)](o.md) ![a ![b](c.png) `d`](e.png)\n",
        "Entity &amp; [t&auml;](t.md) ![&lt;](p.png)\n",
        "~~gone~~ ~one~\n",
        "- outer\n  - inner [n](n.md)\n    > quoted <em>q</em>\n",
        "> - in quote\n>   ![qp](qp.png)\n",
        "`code [not](link) <b>` and ``a ` b``\n",
        "[a [nested] link](x.md) [t](<a b.md> 'tt') [p](u.md (paren))\n",
        "*[em link](e.md)* **![strong](s.png)**\n",
        "# Closed #\n\n### Three ### extra\n",
        "| :- | -: |\n|:--|--:|\n| l | r |\n",
        "Hard  \nbreak with spaces\n",
        "[<https://in.link>](i.md)\n",
        "[^long]: First.\n\n    Second paragraph [y](y.md).\n",
        "[multi]:\n  m.md\n  \"Title\"\n",
        "[angle]: <a b.md> (Paren title)\n",
        "[ent](a&amp;b.md) ![x](%20y.png)\n",
        "Юникод [ссылка](глава.md) ![картинка](рис.png \"Подпись\")\n",
        "<script>\nalert(1)\n</script>\n",
        "<!--\nmulti\n-->\n",
        "<?php x ?>\n",
        "Text then\n<div>not interrupting?</div>\n",
        "",
    ];

    #[test]
    fn both_parsers_read_the_same_texts_put_together() {
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = |bound: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            usize::try_from(state % u64::try_from(bound).unwrap()).unwrap()
        };
        let mut agreed = 0;
        for _ in 0..5000 {
            let count = 1 + next(9);
            let mut text = String::new();
            for _ in 0..count {
                text.push_str(PIECES[next(PIECES.len())]);
                text.push_str(["", "\n", "\n\n"][next(3)]);
            }
            if let Some(quick) = fast(&text) {
                assert_eq!(quick, exact(&text), "{text:?}");
                agreed += 1;
            }
        }
        // The texts `pulldown-cmark` cannot be trusted with go to `markdown`,
        // but most texts do not.
        assert!(agreed > 4000, "{agreed}");
    }

    #[test]
    fn indentation_is_added_only_where_nothing_else_stands_in_front() {
        assert_eq!(with_indentation("  [a]: #a", 2..9), 0..9);
        assert_eq!(with_indentation("> [a]: #a", 2..9), 2..9);
    }

    #[test]
    fn identifiers_are_made_as_markdown_makes_them() {
        assert_eq!(identifier("b c"), "bc");
        assert_eq!(identifier(" a  B\nc "), "a b c");
        assert_eq!(identifier("Straße"), "strasse");
    }

    #[test]
    fn a_second_definition_of_a_label_goes_to_markdown() {
        let text = "[a]: #a\n[a]: #b\n";
        assert_eq!(fast(text), None);
        assert_eq!(parse(text).definitions.len(), 2);
    }

    #[test]
    fn a_label_with_an_escape_goes_to_markdown() {
        let text = "[a\\_b]: #a_b\n";
        assert_eq!(fast(text), None);
        assert_eq!(parse(text).definitions[0].label, "a_b");
    }

    #[test]
    fn blocks_that_run_into_each_other_go_to_markdown() {
        for text in [
            "Text\n| a |\n|---|\n| b |\n",
            "| a |\n|---|\n| b |\nText\n",
            "| a |\n|---|\nrow\n",
            "Text\n    indented\n",
            "> [q]: #q\n  [d]: #d\n",
            "> - item\n>   text\n| a |\n|---|\n| b |\n",
            "> [q]: #q\n| a |\n|---|\n| b |\n",
        ] {
            assert_eq!(fast(text), None, "{text:?}");
        }
    }

    #[test]
    fn blocks_with_empty_lines_between_them_stay_with_pulldown_cmark() {
        let text = "Text\n\n| a |\n|---|\n| b |\n\n> quote\n\n[d]: #d\n";
        assert!(fast(text).is_some());
        let drawing = "```\n+---+\n| a |\n+---+\n```\n";
        assert!(fast(drawing).is_some());
    }

    #[test]
    fn an_xmpp_autolink_goes_to_markdown() {
        let text = "Write to xmpp:me@example.org.\n";
        assert_eq!(fast(text), None);
        assert!(matches!(
            parse(text).spans.as_slice(),
            [super::Span::Link { url, .. }] if url == "xmpp:me@example.org"
        ));
    }
}
