//! The footnotes of a chapter as the Kit draws them.
//!
//! The Markdown view of GPUI Kit draws GFM footnotes as GitHub does: it takes
//! every definition out of its place, numbers the footnotes in the order
//! they are first referenced, raises the number in place of each reference
//! as a link to `#fn-N`, and lists the referenced footnotes in one block
//! after the text, each with links back to `#fnref-N` (`#fnref-N-K` for a
//! later reference). An unreferenced footnote is not drawn.
//!
//! The Kit follows those links by scrolling its own list, which a paged text
//! does not use and which leaves nothing to return to. The widget therefore
//! works out the same numbering from the source, so that it can tell which
//! block holds the list, which reference a click falls on and where a link
//! to a footnote leads, and follow it itself.

use std::collections::HashMap;
use std::ops::Range;

use markdown::ParseOptions;
use markdown::mdast::{FootnoteDefinition, Node};

/// The footnotes of a text, numbered and placed as the Kit draws them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Footnotes {
    /// The line each top-level footnote definition starts at, ascending: the
    /// Kit takes these blocks out of their place, referenced or not.
    pub(super) taken: Vec<u32>,
    /// The definition of the footnote numbered `N`, at `N - 1`, as a span of
    /// the source. The list after the text shows them in this order.
    pub(super) listed: Vec<Range<u32>>,
    /// Every reference the Kit links, in the order it meets them: its span of
    /// the source and the number of its footnote.
    pub(super) references: Vec<(Range<u32>, usize)>,
}

impl Footnotes {
    /// Works the footnotes of `text` out. A text without `[^` has none, and
    /// is not parsed.
    pub(super) fn of(text: &str) -> Self {
        if !text.contains("[^") {
            return Self::default();
        }
        markdown::to_mdast(text, &ParseOptions::gfm())
            .ok()
            .map_or_else(Self::default, |root| Self::of_tree(text, &root))
    }

    fn of_tree(text: &str, root: &Node) -> Self {
        let mut definitions = HashMap::new();
        collect_definitions(root, &mut definitions);
        let taken = root
            .children()
            .map_or_default(Vec::as_slice)
            .iter()
            .filter(|node| matches!(node, Node::FootnoteDefinition(_)))
            .filter_map(Node::position)
            .map(|position| to_offset(line_start(text, position.start.offset)))
            .collect();
        let mut numbering = Numbering {
            definitions,
            numbered: Vec::new(),
            references: Vec::new(),
        };
        numbering.walk(root);
        // Numbering a footnote's text may number another, listed after it.
        let mut next = 0;
        while let Some(definition) = numbering.numbered.get(next).copied() {
            for child in &definition.children {
                numbering.walk(child);
            }
            next += 1;
        }
        let listed = numbering
            .numbered
            .iter()
            .filter_map(|definition| definition.position.as_ref())
            .map(|position| to_offset(position.start.offset)..to_offset(position.end.offset))
            .collect();
        Self {
            taken,
            listed,
            references: numbering.references,
        }
    }

    /// Whether the Kit draws a list of footnotes after the text.
    pub(super) fn has_list(&self) -> bool {
        !self.listed.is_empty()
    }

    /// The references whose span holds `offset`, its ends included, with the
    /// start of the definition each leads to.
    pub(super) fn references_at(
        &self,
        offset: u32,
    ) -> impl Iterator<Item = (Range<u32>, u32)> + '_ {
        self.references
            .iter()
            .filter(move |(span, _)| span.start <= offset && offset <= span.end)
            .filter_map(|(span, number)| Some((span.clone(), self.definition(*number)?)))
    }

    /// Where the definition of the footnote numbered `number` starts.
    fn definition(&self, number: usize) -> Option<u32> {
        self.listed
            .get(number.checked_sub(1)?)
            .map(|span| span.start)
    }

    /// Where a link the Kit made for a footnote leads in the source: the
    /// definition for `#fn-N`, the reference for `#fnref-N` and `#fnref-N-K`.
    /// `None` for any other destination.
    pub(super) fn target(&self, destination: &str) -> Option<u32> {
        let fragment = destination.strip_prefix('#')?;
        if let Some(number) = fragment.strip_prefix("fn-") {
            return self.definition(number.parse().ok()?);
        }
        let reference = fragment.strip_prefix("fnref-")?;
        let (number, nth): (usize, usize) = match reference.split_once('-') {
            Some((number, nth)) => (number.parse().ok()?, nth.parse().ok()?),
            None => (reference.parse().ok()?, 1),
        };
        self.references
            .iter()
            .filter(|(_, of)| *of == number)
            .nth(nth.checked_sub(1)?)
            .map(|(span, _)| span.start)
    }
}

/// Numbers the footnotes as their references are met.
struct Numbering<'a> {
    definitions: HashMap<&'a str, &'a FootnoteDefinition>,
    numbered: Vec<&'a FootnoteDefinition>,
    references: Vec<(Range<u32>, usize)>,
}

impl<'a> Numbering<'a> {
    /// Meets the references of `node` in the order of the text, leaving out
    /// the definitions, which are footnotes of their own.
    fn walk(&mut self, node: &'a Node) {
        match node {
            Node::FootnoteDefinition(_) => {}
            Node::FootnoteReference(reference) => {
                let Some(definition) = self.definitions.get(reference.identifier.as_str()) else {
                    return;
                };
                let known = self
                    .numbered
                    .iter()
                    .position(|numbered| std::ptr::eq(*numbered, *definition));
                let number = if let Some(ix) = known {
                    ix + 1
                } else {
                    self.numbered.push(definition);
                    self.numbered.len()
                };
                if let Some(position) = &reference.position {
                    let span = to_offset(position.start.offset)..to_offset(position.end.offset);
                    self.references.push((span, number));
                }
            }
            _ => {
                for child in node.children().map_or_default(Vec::as_slice) {
                    self.walk(child);
                }
            }
        }
    }
}

/// Every footnote definition of `node`, at any depth, by its identifier; the
/// first of an identifier wins, as in the Kit.
fn collect_definitions<'a>(
    node: &'a Node,
    definitions: &mut HashMap<&'a str, &'a FootnoteDefinition>,
) {
    if let Node::FootnoteDefinition(definition) = node {
        definitions
            .entry(definition.identifier.as_str())
            .or_insert(definition);
    }
    for child in node.children().map_or_default(Vec::as_slice) {
        collect_definitions(child, definitions);
    }
}

fn line_start(text: &str, offset: usize) -> usize {
    text.as_bytes()
        .get(..offset)
        .and_then(|before| before.iter().rposition(|&byte| byte == b'\n'))
        .map_or(0, |newline| newline + 1)
}

fn to_offset(offset: usize) -> u32 {
    u32::try_from(offset).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, needle: &str) -> u32 {
        u32::try_from(text.find(needle).unwrap()).unwrap()
    }

    fn is_listed(notes: &Footnotes, offset: u32) -> bool {
        notes.listed.iter().any(|span| span.contains(&offset))
    }

    #[test]
    fn a_text_without_footnotes_has_none() {
        assert_eq!(
            Footnotes::of("Plain [link](x.md) text.\n"),
            Footnotes::default()
        );
        assert!(!Footnotes::default().has_list());
    }

    #[test]
    fn footnotes_are_numbered_in_the_order_of_their_first_reference() {
        let text = "One[^b] two[^a] three[^b].\n\n[^a]: First written.\n\n[^b]: Second written.\n";
        let notes = Footnotes::of(text);
        assert_eq!(
            notes
                .listed
                .iter()
                .map(|span| span.start)
                .collect::<Vec<_>>(),
            [at(text, "[^b]:"), at(text, "[^a]:")]
        );
        let numbers: Vec<usize> = notes.references.iter().map(|(_, n)| *n).collect();
        assert_eq!(numbers, [1, 2, 1]);
        assert_eq!(notes.references[0].0.start, at(text, "[^b] two"));
        assert_eq!(notes.taken, [at(text, "[^a]:"), at(text, "[^b]:")]);
    }

    #[test]
    fn an_unreferenced_footnote_is_taken_out_but_not_listed() {
        let text = "Text[^used].\n\n[^used]: Shown.\n\n[^unused]: Not shown.\n";
        let notes = Footnotes::of(text);
        assert_eq!(notes.listed.len(), 1);
        assert_eq!(notes.taken.len(), 2);
        assert!(is_listed(&notes, at(text, "Shown")));
        assert!(!is_listed(&notes, at(text, "Not shown")));
    }

    #[test]
    fn definitions_without_references_make_no_list() {
        let notes = Footnotes::of("Text.\n\n[^alone]: Never referenced.\n");
        assert!(!notes.has_list());
        assert_eq!(notes.taken.len(), 1);
    }

    #[test]
    fn a_footnote_referenced_only_from_a_footnote_is_numbered_after_it() {
        let text = "Text[^outer].\n\n[^inner]: Inner.\n\n[^outer]: Outer, see[^inner].\n";
        let notes = Footnotes::of(text);
        assert_eq!(
            notes
                .listed
                .iter()
                .map(|span| span.start)
                .collect::<Vec<_>>(),
            [at(text, "[^outer]:"), at(text, "[^inner]:")]
        );
        assert_eq!(notes.references.last().map(|(_, n)| *n), Some(2));
    }

    #[test]
    fn a_definition_inside_a_block_is_listed_but_its_block_stays() {
        let text = "Text[^n].\n\n> Quoted.\n>\n> [^n]: In a quote.\n";
        let notes = Footnotes::of(text);
        assert_eq!(notes.taken, Vec::<u32>::new());
        assert!(is_listed(&notes, at(text, "In a quote")));
    }

    #[test]
    fn a_link_of_the_kit_leads_to_a_definition_or_back_to_a_reference() {
        let text = "A[^n] and B[^n].\n\n[^n]: The note.\n";
        let notes = Footnotes::of(text);
        assert_eq!(notes.target("#fn-1"), Some(at(text, "[^n]:")));
        assert_eq!(notes.target("#fnref-1"), Some(at(text, "[^n] and")));
        assert_eq!(notes.target("#fnref-1-2"), Some(at(text, "[^n].")));
        assert_eq!(notes.target("#fnref-1-3"), None);
        assert_eq!(notes.target("#fnref-1-0"), None);
        assert_eq!(notes.target("#fn-2"), None);
        assert_eq!(notes.target("#fn-0"), None);
        assert_eq!(notes.target("#fn-x"), None);
        assert_eq!(notes.target("fn-1"), None);
        assert_eq!(notes.target("#other"), None);
    }

    #[test]
    fn a_reference_is_found_at_either_end_of_its_span() {
        let text = "Word[^n] after.\n\n[^n]: The note.\n";
        let notes = Footnotes::of(text);
        let start = at(text, "[^n] after");
        let end = start + 4;
        let definition = at(text, "[^n]:");
        for offset in [start, start + 2, end] {
            let found: Vec<_> = notes.references_at(offset).collect();
            assert_eq!(found, [(start..end, definition)], "{offset}");
        }
        assert_eq!(notes.references_at(end + 1).count(), 0);
    }
}
