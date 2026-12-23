use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Flow, OrCrash};
use crate::kind::{
    ANNOTATION_ENTRY, CLASS, CLASS_BODY, ENUM_ENTRY, ENUM_KEYWORD, KindSet, MODIFIER_LIST, RBRACE,
};
use crate::tree::{Node, Tree};

#[derive(Default)]
pub struct EnumWrappingRule {
    indent: String,
}

fn is_annotated(tree: &Tree, entry: Node) -> bool {
    tree.find_child(entry, MODIFIER_LIST)
        .is_some_and(|modifiers| tree.has_child(modifiers, ANNOTATION_ENTRY))
}

fn needs_wrapping(tree: &Tree, body: Node) -> bool {
    tree.text_contains(body, '\n')
        || tree.children(body).any(|child| {
            (tree.kind(child) == ENUM_ENTRY && is_annotated(tree, child))
                || tree
                    .children(child)
                    .any(|element| tree.is_part_of_comment(element))
        })
}

fn comment_before_first_entry(tree: &Tree, body: Node) -> Option<Node> {
    let entry = tree.find_child(body, ENUM_ENTRY)?;
    let entry = tree.first_child_leaf_or_self(entry);
    tree.leaves_including_self(tree.first_child_leaf_or_self(body))
        .take_while(|leaf| *leaf != entry)
        .find(|leaf| tree.is_part_of_comment(*leaf))
}

fn wrap_closing_brace(tree: &mut Tree, body: Node, emitter: &mut Emitter) -> Flow {
    let Some(brace) = tree.find_child(body, RBRACE) else {
        return Ok(());
    };
    let expected = tree.indent(tree.parent(body).or_crash()?);
    let is_wrapped = tree
        .prev_leaf(brace)
        .is_some_and(|leaf| tree.leaf_text(leaf) == expected);
    if !is_wrapped && emitter.emit(tree.start(brace), "Expected newline before '}'") {
        tree.upsert_white_space_before(brace, &expected);
    }
    Ok(())
}

impl EnumWrappingRule {
    fn sibling_indent(&self, tree: &Tree, node: Node) -> Flow<String> {
        let parent = tree.parent(node).or_crash()?;
        Ok(format!("{}{}", tree.indent(parent), self.indent))
    }

    fn wrap_first_comment(&self, tree: &mut Tree, body: Node, emitter: &mut Emitter) -> Flow<bool> {
        let Some(comment) = comment_before_first_entry(tree, body) else {
            return Ok(false);
        };
        let expected = format!("{}{}", tree.indent(body), self.indent);
        if tree
            .prev_leaf(comment)
            .is_some_and(|leaf| tree.leaf_text(leaf) == expected)
        {
            return Ok(false);
        }
        if emitter.emit(
            tree.start(body),
            "Expected a (single) newline before comment",
        ) {
            let indent = self.sibling_indent(tree, body)?;
            tree.upsert_white_space_before(comment, &indent);
        }
        Ok(true)
    }

    fn wrap_entry(&self, tree: &mut Tree, entry: Node, emitter: &mut Emitter) -> Flow {
        let previous = tree.prev_leaf_where(entry, |leaf| {
            !tree.is_part_of_comment(leaf) && !tree.is_white_space_without_newline(leaf)
        });
        if let Some(previous) = previous
            && !tree.is_white_space_with_newline(previous)
            && emitter.emit(
                tree.start(entry),
                "Enum entry should start on a separate line",
            )
        {
            let indent = self.sibling_indent(tree, entry)?;
            tree.upsert_white_space_after(previous, &indent);
        }
        Ok(())
    }

    fn separate_declarations(&self, tree: &mut Tree, body: Node, emitter: &mut Emitter) -> Flow {
        let next = tree
            .children(body)
            .filter(|child| tree.kind(*child) == ENUM_ENTRY)
            .last()
            .and_then(|entry| {
                tree.siblings(entry)
                    .find(|sibling| !tree.is_part_of_comment(*sibling))
            })
            .filter(|next| !tree.is_kind(tree.next_code_sibling(*next), RBRACE));
        let Some(next) = next else {
            return Ok(());
        };
        let expected = format!("\n{}", self.sibling_indent(tree, body)?);
        if tree.text(next) != expected
            && emitter.emit(
                tree.start(next) + 1,
                "Expected blank line between enum entries and other declaration(s)",
            )
        {
            tree.upsert_white_space_before(next, &expected);
        }
        Ok(())
    }
}

impl Rule for EnumWrappingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[CLASS])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.indent = config.indent_config().indent;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != CLASS || !tree.has_modifier(node, ENUM_KEYWORD) {
            return Ok(());
        }
        let Some(body) = tree.find_child(node, CLASS_BODY) else {
            return Ok(());
        };
        if self.wrap_first_comment(tree, body, emitter)? || needs_wrapping(tree, body) {
            let entries: Vec<Node> = tree
                .children(body)
                .filter(|child| tree.kind(*child) == ENUM_ENTRY)
                .collect();
            for entry in entries {
                self.wrap_entry(tree, entry, emitter)?;
            }
            wrap_closing_brace(tree, body, emitter)?;
        }
        self.separate_declarations(tree, body, emitter)
    }
}
