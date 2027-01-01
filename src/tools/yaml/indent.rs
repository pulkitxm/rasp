use oxc_formatter_yaml::yaml_parser::ast::{Content, FlowSequenceEntry, MappingItem, Node};

use super::check::Found;
use super::config::{Indentation, Loose, Sequences, Spaces};

pub(super) struct Indent<'a> {
    source: &'a str,
    unit: Option<usize>,
    sequences: Sequences,
}

#[derive(Clone, Copy)]
enum Place {
    Exactly(usize),
    DeeperThan(usize),
}

impl<'a> Indent<'a> {
    pub(super) const fn new(source: &'a str, options: &Indentation) -> Self {
        Self {
            source,
            unit: match options.spaces {
                Spaces::Number(number) => Some(number),
                Spaces::Consistent(_) => None,
            },
            sequences: options.indent_sequences,
        }
    }

    pub(super) fn document(&mut self, node: &Node<'_>, found: &mut Found<'_>) {
        self.check(node, Place::Exactly(0), found);
        self.inside(node, 0, found);
    }

    fn first_column(&self, at: usize) -> Option<usize> {
        let before = self.source.get(..at)?;
        let line = before.trim_end_matches(' ');
        (line.is_empty() || line.ends_with(['\n', '\u{feff}'])).then(|| before.len() - line.len())
    }

    fn column(&self, at: usize) -> usize {
        let before = self.source.get(..at).unwrap_or_default();
        let start = before.rfind('\n').map_or(0, |end| end + 1);
        before.get(start..).unwrap_or_default().chars().count()
    }

    fn check(&mut self, node: &Node<'_>, place: Place, found: &mut Found<'_>) {
        let start = node.span.start as usize;
        let content = node.content.span().start as usize;
        self.place(start, place, found);
        if content != start {
            self.place(content, place, found);
        }
    }

    fn place(&mut self, at: usize, place: Place, found: &mut Found<'_>) {
        let Some(column) = self.first_column(at) else {
            return;
        };
        let wanted = match place {
            Place::Exactly(wanted) => wanted,
            Place::DeeperThan(base) => match self.unit {
                Some(unit) => base + unit,
                None if column > base => {
                    self.unit = Some(column - base);
                    return;
                }
                None => {
                    found.place("yaml/indentation", at, || {
                        format!("indented by {column} spaces, expected are more than {base}")
                    });
                    return;
                }
            },
        };
        if column != wanted {
            found.place("yaml/indentation", at, || {
                format!("indented by {column} spaces, expected are {wanted}")
            });
        }
    }

    fn value(&mut self, node: Option<&Node<'_>>, base: usize, found: &mut Found<'_>) {
        let Some(node) = node else {
            return;
        };
        let place = if matches!(node.content, Content::Sequence(_)) {
            self.sequence(node, base)
        } else {
            Place::DeeperThan(base)
        };
        self.check(node, place, found);
        self.inside(node, base, found);
    }

    fn sequence(&mut self, node: &Node<'_>, base: usize) -> Place {
        let is_flat = self.first_column(node.content.span().start as usize) == Some(base);
        let is_indented = match self.sequences {
            Sequences::Indented(is_indented) => is_indented,
            Sequences::Loose(Loose::Whatever) => !is_flat,
            Sequences::Loose(Loose::Consistent) => {
                self.sequences = Sequences::Indented(!is_flat);
                !is_flat
            }
        };
        if is_indented {
            Place::DeeperThan(base)
        } else {
            Place::Exactly(base)
        }
    }

    fn below(&mut self, node: Option<&Node<'_>>, base: usize, found: &mut Found<'_>) {
        if let Some(node) = node {
            self.check(node, Place::DeeperThan(base), found);
            self.inside(node, base, found);
        }
    }

    fn inside(&mut self, node: &Node<'_>, base: usize, found: &mut Found<'_>) {
        let span = node.content.span();
        match &node.content {
            Content::Mapping(mapping) => {
                let column = self.column(span.start as usize);
                for item in &mapping.children {
                    self.below(item.key_content(), column, found);
                    self.value(item.value_content(), column, found);
                }
            }
            Content::Sequence(list) => {
                let column = self.column(span.start as usize);
                for item in &list.children {
                    self.below(item.content.as_deref(), column, found);
                }
            }
            Content::FlowMapping(mapping) => {
                let first = mapping.children.first().map(|item| item.span.start);
                let place = self.in_brackets(span.start, first, base);
                for item in &mapping.children {
                    self.pair(item, place, found);
                }
                self.close(span.end, base, found);
            }
            Content::FlowSequence(list) => {
                let first = list.children.first().map(|entry| match entry {
                    FlowSequenceEntry::Item(node) => node.span.start,
                    FlowSequenceEntry::Pair(item) => item.span.start,
                });
                let place = self.in_brackets(span.start, first, base);
                for entry in &list.children {
                    match entry {
                        FlowSequenceEntry::Item(node) => {
                            self.check(node, place, found);
                            self.inside(node, self.base_of(place), found);
                        }
                        FlowSequenceEntry::Pair(item) => self.pair(item, place, found),
                    }
                }
                self.close(span.end, base, found);
            }
            _ => {}
        }
    }

    fn pair(&mut self, item: &MappingItem<'_>, place: Place, found: &mut Found<'_>) {
        self.place(item.span.start as usize, place, found);
        let inner = self.base_of(place);
        if let Some(key) = item.key_content() {
            self.inside(key, inner, found);
        }
        self.below(item.value_content(), inner, found);
    }

    fn in_brackets(&self, open: u32, first: Option<u32>, base: usize) -> Place {
        let first = first.unwrap_or(open) as usize;
        let gap = self.source.get(open as usize..first).unwrap_or_default();
        if gap.contains('\n') {
            Place::DeeperThan(base)
        } else {
            Place::Exactly(self.column(first))
        }
    }

    const fn base_of(&self, place: Place) -> usize {
        match (place, self.unit) {
            (Place::Exactly(column), _) => column,
            (Place::DeeperThan(base), Some(unit)) => base + unit,
            (Place::DeeperThan(base), None) => base,
        }
    }

    fn close(&mut self, end: u32, base: usize, found: &mut Found<'_>) {
        self.place(end as usize - 1, Place::Exactly(base), found);
    }
}
