use super::no_single_line_block_comment::is_blank;
use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{ARROW, BLOCK, KindSet, WHEN, WHEN_ENTRY};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct WhenEntryBracing {
    indent: String,
}

fn has_braces(tree: &Tree, arrow: Node) -> bool {
    tree.siblings(arrow)
        .any(|sibling| tree.kind(sibling) == BLOCK)
}

fn is_multiline(tree: &Tree, arrow: Node) -> bool {
    tree.siblings(arrow)
        .any(|sibling| tree.text_contains(sibling, '\n'))
}

fn without_margins(text: &str) -> String {
    let mut lines = text.split('\n');
    let mut result = lines.next().unwrap_or_default().to_owned();
    for line in lines {
        result.push('\n');
        result.push_str(
            line.trim_start_matches(is_blank)
                .strip_prefix('|')
                .unwrap_or(line),
        );
    }
    result
}

fn parse_entry(tree: &mut Tree, entry: &str) -> Option<Node> {
    let text = format!("when {{\n{}\n}}", without_margins(entry));
    let snippet = tree.create_from_text(&text)?;
    let when = tree.find_child(snippet, WHEN)?;
    tree.find_child(when, WHEN_ENTRY)
}

fn end_of_line(tree: &Tree, node: Node) -> Option<Node> {
    let last = std::iter::once(node)
        .chain(tree.siblings(node))
        .take_while(|sibling| !tree.is_white_space_with_newline(*sibling))
        .last()?;
    tree.next(last)
        .map(|next| tree.first_child_leaf_or_self(next))
}

fn remove_until(tree: &mut Tree, first: Node, stop: Node) {
    let mut current = Some(first);
    while let Some(node) = current.filter(|node| *node != stop) {
        current = tree.next(node);
        tree.remove(node);
    }
}

fn braced_entry(tree: &Tree, entry: Node, arrow: Node, stop: Node, indent: &str) -> String {
    let entry_indent = tree.indent_without_newline(entry);
    let condition = tree.joined_text(
        tree.leaves_including_self(tree.first_child_leaf_or_self(entry))
            .take_while(|leaf| tree.kind(*leaf) != ARROW),
    );
    let body = tree.joined_text(
        tree.leaves(arrow)
            .skip_while(|leaf| tree.is_white_space(*leaf))
            .take_while(|leaf| *leaf != stop),
    );
    format!(
        "{entry_indent}{} -> {{{}{indent}{body}\n{entry_indent}}}",
        condition.trim_end_matches(' '),
        tree.indent(arrow),
    )
}

impl WhenEntryBracing {
    fn add_braces(&self, tree: &mut Tree, entry: Node, arrow: Node) -> Flow {
        tree.prev(entry).or_crash()?;
        let parent = tree.parent(entry).or_crash()?;
        let stop = end_of_line(tree, entry).or_crash()?;
        let text = braced_entry(tree, entry, arrow, stop, &self.indent);
        let new = parse_entry(tree, &text).or_crash()?;
        remove_until(tree, entry, stop);
        tree.add_child(parent, new, Some(stop));
        Ok(())
    }
}

impl Rule for WhenEntryBracing {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[WHEN])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config().indent;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != WHEN {
            return Ok(());
        }
        let entries: Vec<(Node, Node)> = tree
            .children(node)
            .filter(|child| tree.kind(*child) == WHEN_ENTRY)
            .filter_map(|entry| Some((entry, tree.find_child(entry, ARROW)?)))
            .collect();
        if !entries
            .iter()
            .any(|(_, arrow)| has_braces(tree, *arrow) || is_multiline(tree, *arrow))
        {
            return Ok(());
        }
        let unbraced: Vec<(Node, Node)> = entries
            .into_iter()
            .filter(|(_, arrow)| !has_braces(tree, *arrow))
            .collect();
        for (entry, arrow) in unbraced {
            let body = tree
                .siblings(arrow)
                .find(|sibling| !tree.is_white_space(*sibling))
                .unwrap_or(arrow);
            if emitter.emit(
                tree.start(body),
                "Body of when entry should be surrounded by braces if any when entry body is surrounded by braces or has a multiline body",
            ) {
                self.add_braces(tree, entry, arrow)?;
            }
        }
        Ok(())
    }
}
