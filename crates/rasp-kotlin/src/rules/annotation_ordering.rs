use std::iter;
use std::sync::LazyLock;

use regex::Regex;

use super::annotation::annotation_name;
use crate::attachment::is_beside_comment;
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ANNOTATED_EXPRESSION, ANNOTATION, ANNOTATION_ENTRY, ANNOTATION_TARGET, FILE_ANNOTATION_LIST,
    Kind, KindSet, MODIFIER_LIST,
};
use crate::tree::{Node, Tree, utf16_len};

const ANNOTATION_CONTAINERS: &[Kind] = &[ANNOTATED_EXPRESSION, FILE_ANNOTATION_LIST, MODIFIER_LIST];
const ANNOTATIONS: &[Kind] = &[ANNOTATION_ENTRY, ANNOTATION];
const MAX_SHORTENED_LENGTH: usize = 15;
const CUT_OFF: &str = "...]";

static WHITE_SPACE_RUN: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"[ \t\n\x0B\x0C\r]+").ok());

type Line = Vec<Node>;

#[derive(Default)]
pub struct AnnotationOrderRule {
    careful: bool,
    custom_order: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Entry,
    Array,
    Targeted,
    Other,
}

impl Group {
    fn of(tree: &Tree, node: Node) -> Self {
        let kind = tree.kind(node);
        if !ANNOTATIONS.contains(&kind) {
            Self::Other
        } else if tree.has_child(node, ANNOTATION_TARGET) {
            Self::Targeted
        } else if kind == ANNOTATION {
            Self::Array
        } else {
            Self::Entry
        }
    }
}

type Key = (Group, Option<Vec<u16>>, usize, Vec<u16>);

struct Violation {
    offset: usize,
    message: String,
    fixable: bool,
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn is_annotation(tree: &Tree, node: Node) -> bool {
    tree.is_any_kind(node, ANNOTATIONS)
}

fn has_multiple_annotations(tree: &Tree, line: &[Node]) -> bool {
    line.iter()
        .filter(|node| is_annotation(tree, **node))
        .count()
        > 1
}

fn lines(tree: &Tree, container: Node) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut line = Vec::new();
    for child in tree.children(container) {
        line.push(child);
        if tree.is_white_space_with_newline(child) {
            lines.push(std::mem::take(&mut line));
        }
    }
    if line.is_empty() {
        return lines;
    }
    for sibling in tree.siblings(container) {
        if tree.is_code(sibling) {
            break;
        }
        line.push(sibling);
        if tree.is_white_space_with_newline(sibling) {
            break;
        }
    }
    lines.push(line);
    lines
}

fn first_difference(tree: &Tree, left: &[Node], right: &[Node]) -> Option<(Node, Node)> {
    iter::zip(left, right)
        .find(|(left, right)| left != right && tree.text(**left) != tree.text(**right))
        .map(|(left, right)| (*left, *right))
}

fn first_line_difference(tree: &Tree, left: &[Line], right: &[Line]) -> Option<(Node, Node)> {
    first_difference(tree, &left.concat(), &right.concat())
}

fn is_same_order(tree: &Tree, left: &[Line], right: &[Line]) -> bool {
    iter::zip(left, right).all(|(left, right)| {
        left.len() == right.len() && first_difference(tree, left, right).is_none()
    })
}

fn shortened(tree: &Tree, node: Node) -> String {
    let text = tree.text(node);
    let text = WHITE_SPACE_RUN
        .as_ref()
        .map_or_else(|| text.clone(), |regex| regex.replace_all(&text, " "))
        .replace("[ ", "[")
        .replace(" ]", "]");
    if utf16_len(&text) <= MAX_SHORTENED_LENGTH {
        return text;
    }
    let limit = MAX_SHORTENED_LENGTH - CUT_OFF.len();
    let mut length = 0;
    let mut short = String::new();
    for character in text.chars() {
        length += character.len_utf16();
        if length > limit {
            if length - character.len_utf16() < limit {
                short.push('?');
            }
            break;
        }
        short.push(character);
    }
    short.push_str(CUT_OFF);
    short
}

fn cannot_reorder(tree: &Tree, container: Node, lines: &[Line]) -> bool {
    let code_follows_last_annotation = lines.len() > 1
        && lines
            .last()
            .is_some_and(|line| line.iter().any(|node| tree.kind(*node) == ANNOTATION_ENTRY))
        && tree
            .siblings(container)
            .take_while(|sibling| !tree.is_white_space_with_newline(*sibling))
            .any(|sibling| tree.is_code(sibling));
    code_follows_last_annotation
        || lines.iter().any(|line| {
            has_multiple_annotations(tree, line)
                && line.iter().any(|node| tree.is_part_of_comment(*node))
        })
}

fn move_trailing_elements_out(tree: &mut Tree, container: Node) -> Flow {
    while let Some(last) = tree.last(container).filter(|last| !tree.is_code(*last)) {
        let parent = tree.parent(container).or_crash()?;
        let anchor = tree.next(container);
        tree.add_child(parent, last, anchor);
    }
    Ok(())
}

impl AnnotationOrderRule {
    fn description(tree: &Tree, node: Node) -> Flow<String> {
        if tree.kind(node) == ANNOTATION {
            return Ok(tree.text(node).into_owned());
        }
        annotation_name(tree, node).map(str::to_owned).or_crash()
    }

    fn custom_index(&self, description: &str) -> usize {
        self.custom_order
            .iter()
            .position(|name| name == description)
            .unwrap_or(usize::MAX)
    }

    fn key(&self, tree: &Tree, node: Node) -> Flow<Key> {
        let description = Self::description(tree, node)?;
        Ok((
            Group::of(tree, node),
            tree.find_child(node, ANNOTATION_TARGET)
                .map(|target| utf16(&tree.text(target))),
            self.custom_index(&description),
            utf16(&description),
        ))
    }

    fn sorted(&self, tree: &Tree, annotations: &[Node]) -> Flow<Line> {
        let mut keyed = annotations
            .iter()
            .map(|node| Ok((self.key(tree, *node)?, *node)))
            .collect::<Flow<Vec<_>>>()?;
        keyed.sort_by(|(left, _), (right, _)| left.cmp(right));
        Ok(keyed.into_iter().map(|(_, node)| node).collect())
    }

    fn sorted_lines(&self, tree: &Tree, lines: &[Line]) -> Flow<Vec<Line>> {
        let mut annotated = Vec::new();
        let mut others = Vec::new();
        for line in lines {
            let first = *line.first().or_crash()?;
            if is_annotation(tree, first) {
                annotated.push((self.key(tree, first)?, line));
            } else {
                others.push(line);
            }
        }
        annotated.sort_by(|(left, _), (right, _)| left.cmp(right));
        annotated
            .into_iter()
            .map(|(_, line)| line)
            .chain(others)
            .map(|line| self.sorted_within_line(tree, line))
            .collect()
    }

    fn sorted_within_line(&self, tree: &Tree, line: &[Node]) -> Flow<Line> {
        if !has_multiple_annotations(tree, line) {
            return Ok(line.to_vec());
        }
        let annotations: Vec<Node> = line
            .iter()
            .copied()
            .filter(|node| is_annotation(tree, *node))
            .collect();
        let mut sorted = self.sorted(tree, &annotations)?.into_iter();
        Ok(line
            .iter()
            .map(|node| {
                if is_annotation(tree, *node) {
                    sorted.next().unwrap_or(*node)
                } else {
                    *node
                }
            })
            .collect())
    }

    fn array_entries(&self, tree: &Tree, array: Node) -> Flow<Option<(Line, Line)>> {
        if tree.kind(array) != ANNOTATION {
            return Ok(None);
        }
        let entries: Vec<Node> = tree
            .children(array)
            .filter(|child| tree.kind(*child) == ANNOTATION_ENTRY)
            .collect();
        if entries.len() < 2 {
            return Ok(None);
        }
        let sorted = self.sorted(tree, &entries)?;
        Ok(Some((entries, sorted)))
    }

    fn first_unsorted_entry(&self, tree: &Tree, node: Node) -> Flow<Option<(Node, Node)>> {
        Ok(self
            .array_entries(tree, node)?
            .and_then(|(entries, sorted)| first_difference(tree, &entries, &sorted)))
    }

    fn has_unsorted_array(&self, tree: &Tree, lines: &[Line]) -> Flow<bool> {
        for node in lines.iter().flatten() {
            if self.first_unsorted_entry(tree, *node)?.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn custom_order_appendix(&self, tree: &Tree, nodes: [Node; 2]) -> Flow<String> {
        for node in nodes {
            if self.custom_index(&Self::description(tree, node)?) != usize::MAX {
                return Ok(format!(
                    " according to the configured annotation order '{}, *'",
                    self.custom_order.join(", ")
                ));
            }
        }
        Ok(String::new())
    }

    fn unsorted_array_violation(&self, tree: &Tree, lines: &[Line]) -> Flow<Violation> {
        for node in lines.iter().flatten() {
            if let Some((entry, sorted)) = self.first_unsorted_entry(tree, *node)? {
                return Ok(Violation {
                    offset: tree.start(entry),
                    message: format!(
                        "Annotation '{}' in the annotation group '{}' should be sorted alphabetically{}",
                        Self::description(tree, entry)?,
                        shortened(tree, *node),
                        self.custom_order_appendix(tree, [entry, sorted])?
                    ),
                    fixable: true,
                });
            }
        }
        None.or_crash()
    }

    fn violation(&self, tree: &Tree, lines: &[Line], sorted: &[Line]) -> Flow<Violation> {
        let Some((current, expected)) = first_line_difference(tree, lines, sorted) else {
            return self.unsorted_array_violation(tree, lines);
        };
        let mut fixable = true;
        let message = match (Group::of(tree, current), Group::of(tree, expected)) {
            (Group::Array, Group::Entry) => format!(
                "Grouped annotation '{}' should be sorted after all annotations without use-site target",
                shortened(tree, current)
            ),
            (Group::Targeted, Group::Entry) => format!(
                "Annotation with use-site target '{}' should be sorted after all annotations without use-site target",
                shortened(tree, current)
            ),
            (Group::Targeted, Group::Array) => format!(
                "Annotation with use-site target '{}' should be sorted after all grouped annotations without use-site target",
                shortened(tree, current)
            ),
            (Group::Other, expected_group) if expected_group != Group::Other => {
                fixable = false;
                format!(
                    "Unexpected {} '{}' found before annotation '{}'",
                    tree.kind(current).name(),
                    shortened(tree, current),
                    shortened(tree, expected)
                )
            }
            _ => match (tree.kind(current), tree.kind(expected)) {
                (ANNOTATION, ANNOTATION) => {
                    if self.first_unsorted_entry(tree, current)?.is_some()
                        || self.first_unsorted_entry(tree, expected)?.is_some()
                    {
                        return self.unsorted_array_violation(tree, lines);
                    }
                    format!(
                        "Grouped annotation '{}' should be sorted after {}",
                        shortened(tree, current),
                        shortened(tree, expected)
                    )
                }
                (ANNOTATION_ENTRY, ANNOTATION_ENTRY) => format!(
                    "Annotation '{}' should be sorted after '{}'{}",
                    tree.text(current),
                    tree.text(expected),
                    self.custom_order_appendix(tree, [current, expected])?
                ),
                _ => return None.or_crash(),
            },
        };
        Ok(Violation {
            offset: tree.start(current),
            message,
            fixable,
        })
    }

    fn reorder(&self, tree: &mut Tree, container: Node, sorted: &[Line]) -> Flow {
        for node in sorted.iter().flatten().copied() {
            if tree.is_any_kind(tree.parent(node), ANNOTATION_CONTAINERS) || !tree.is_code(node) {
                tree.append(container, node);
            }
        }
        let arrays: Vec<Node> = tree
            .children(container)
            .filter(|child| tree.kind(*child) == ANNOTATION)
            .collect();
        for array in arrays {
            self.sort_array(tree, array)?;
        }
        move_trailing_elements_out(tree, container)
    }

    fn sort_array(&self, tree: &mut Tree, array: Node) -> Flow {
        let Some((entries, sorted)) = self.array_entries(tree, array)? else {
            return Ok(());
        };
        if first_difference(tree, &entries, &sorted).is_none() {
            return Ok(());
        }
        let anchors: Vec<Option<Node>> = entries.iter().map(|entry| tree.next(*entry)).collect();
        for (entry, anchor) in iter::zip(sorted, anchors) {
            if anchor == Some(entry) {
                tree.remove(entry);
            } else {
                tree.add_child(array, entry, anchor);
            }
        }
        Ok(())
    }
}

fn has_comment_beside_annotation(tree: &Tree, container: Node) -> bool {
    is_beside_comment(tree, container)
        || tree
            .children(container)
            .any(|child| tree.kind(child) == ANNOTATION && is_beside_comment(tree, child))
}

impl Rule for AnnotationOrderRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(ANNOTATION_CONTAINERS)
    }

    fn before_first_node(&mut self, config: &Config) {
        self.careful = config.careful;
        self.custom_order = match config.property("ktlint_annotation_ordering") {
            None => Vec::new(),
            Some(value) if value.trim().is_empty() => vec!["unset".to_owned()],
            Some(value) => value
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect(),
        };
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if !tree.is_any_kind(node, ANNOTATION_CONTAINERS) {
            return Ok(());
        }
        let lines = lines(tree, node);
        let has_unsorted_array = self.has_unsorted_array(tree, &lines)?;
        if lines.len() < 2
            && !has_unsorted_array
            && !lines
                .iter()
                .any(|line| has_multiple_annotations(tree, line))
        {
            return Ok(());
        }
        let sorted = self.sorted_lines(tree, &lines)?;
        if !has_unsorted_array && is_same_order(tree, &lines, &sorted) {
            return Ok(());
        }
        let Violation {
            offset,
            message,
            fixable,
        } = self.violation(tree, &lines, &sorted)?;
        if !fixable || cannot_reorder(tree, node, &lines) {
            emitter.report(offset, message);
            return Ok(());
        }
        let fix = emitter.emit_unless(
            self.careful && has_comment_beside_annotation(tree, node),
            offset,
            message,
        );
        if fix {
            self.reorder(tree, node, &sorted)?;
        }
        Ok(())
    }
}
