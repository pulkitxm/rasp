use crate::config::Config;
use crate::engine::{Emitter, Rule};
use crate::ext::{Crash, Flow, OrCrash};
use crate::kind::{
    ANNOTATION_ENTRY, COLON, COMMA, KindSet, MODIFIER_LIST, RPAR, TYPE_REFERENCE, VALUE_PARAMETER,
    VALUE_PARAMETER_LIST, WHITE_SPACE,
};
use crate::tree::{Node, Tree, utf16_len};

#[derive(Default)]
pub struct ParameterListSpacingRule {
    max_line_length: usize,
}

fn remove_space(tree: &mut Tree, space: Node, emitter: &mut Emitter) {
    if emitter.emit(tree.start(space), "Unexpected whitespace") {
        tree.remove(space);
    }
}

fn replace_with_single_space(tree: &mut Tree, space: Node, emitter: &mut Emitter) {
    if tree.leaf_text(space) != " " && emitter.emit(tree.start(space), "Expected a single space") {
        tree.replace_text_with(space, " ");
    }
}

fn add_missing_space(tree: &mut Tree, separator: Node, emitter: &mut Emitter) {
    let message = if tree.kind(separator) == COMMA {
        "Whitespace after ',' is missing"
    } else {
        "Whitespace after ':' is missing"
    };
    if emitter.emit(tree.start(separator), message) {
        tree.upsert_white_space_after(separator, " ");
    }
}

fn visit_space_in_list(
    tree: &mut Tree,
    space: Node,
    has_no_comments: bool,
    emitter: &mut Emitter,
) -> Flow {
    let list = tree.parent(space).or_crash()?;
    let is_indent = tree.text_contains(space, '\n');
    if !tree.has_child(list, VALUE_PARAMETER) && has_no_comments {
        remove_space(tree, space, emitter);
        return Ok(());
    }
    let before_first = || {
        !tree
            .siblings_before(space)
            .any(|sibling| tree.kind(sibling) == VALUE_PARAMETER)
    };
    let after_last = || {
        !tree
            .siblings(space)
            .any(|sibling| tree.kind(sibling) == VALUE_PARAMETER)
    };
    if !is_indent && (before_first() || after_last()) {
        if has_no_comments {
            remove_space(tree, space, emitter);
        }
    } else if tree.is_kind(tree.next_code_sibling(space), COMMA) {
        remove_space(tree, space, emitter);
    } else if !is_indent && tree.leaf_text(space) != " " {
        if !tree.is_kind(tree.prev_code_sibling(space), COMMA) {
            return Err(Crash);
        }
        replace_with_single_space(tree, space, emitter);
    }
    Ok(())
}

fn visit_comma(tree: &mut Tree, comma: Node, emitter: &mut Emitter) {
    if tree
        .next_leaf(comma)
        .is_some_and(|next| !matches!(tree.kind(next), WHITE_SPACE | RPAR))
    {
        add_missing_space(tree, comma, emitter);
    }
}

fn follows_annotation(tree: &Tree, space: Node) -> Flow<bool> {
    let Some(previous) = tree.prev_code_sibling(space) else {
        return Ok(false);
    };
    if tree.kind(previous) == MODIFIER_LIST {
        return Ok(tree.is_kind(tree.last(previous), ANNOTATION_ENTRY));
    }
    if !tree.is_kind(tree.parent(previous), MODIFIER_LIST) {
        return Err(Crash);
    }
    Ok(tree.kind(previous) == ANNOTATION_ENTRY)
}

fn visit_space_after_modifier(tree: &mut Tree, space: Node, emitter: &mut Emitter) -> Flow {
    if !(tree.text_contains(space, '\n') && follows_annotation(tree, space)?) {
        replace_with_single_space(tree, space, emitter);
    }
    Ok(())
}

fn visit_modifiers(tree: &mut Tree, parameter: Node, emitter: &mut Emitter) -> Flow {
    let Some(modifiers) = tree.find_child(parameter, MODIFIER_LIST) else {
        return Ok(());
    };
    let spaces: Vec<Node> = tree
        .children(modifiers)
        .filter(|child| tree.is_white_space(*child))
        .collect();
    for space in spaces {
        visit_space_after_modifier(tree, space, emitter)?;
    }
    if let Some(space) = tree
        .next(modifiers)
        .filter(|next| tree.is_white_space(*next))
    {
        visit_space_after_modifier(tree, space, emitter)?;
    }
    Ok(())
}

fn line_length(tree: &Tree, node: Node) -> Flow<usize> {
    tree.line_length(tree.drop_trailing_eol_comment(tree.leaves_on_line(node)))
}

impl ParameterListSpacingRule {
    fn type_does_not_fit(&self, tree: &Tree, space: Node) -> Flow<bool> {
        let Some(reference) = tree
            .next_code_sibling(space)
            .filter(|next| tree.kind(*next) == TYPE_REFERENCE)
        else {
            return Ok(false);
        };
        let text = tree.leaf_text(space);
        let indent = utf16_len(text.rsplit('\n').next().unwrap_or(text));
        let length = line_length(tree, space)? + 1 + line_length(tree, reference)?;
        Ok(length > self.max_line_length + indent)
    }

    fn visit_colon(&self, tree: &mut Tree, parameter: Node, emitter: &mut Emitter) -> Flow {
        let Some(colon) = tree.find_child(parameter, COLON) else {
            return Ok(());
        };
        if let Some(space) = tree
            .prev_leaf(colon)
            .filter(|leaf| tree.is_white_space(*leaf))
        {
            remove_space(tree, space, emitter);
        }
        let Some(space) = tree
            .next_leaf(colon)
            .filter(|leaf| tree.is_white_space(*leaf))
        else {
            add_missing_space(tree, colon, emitter);
            return Ok(());
        };
        if tree.text_contains(space, '\n') {
            let has_modifiers = tree
                .find_child(parameter, TYPE_REFERENCE)
                .is_some_and(|reference| tree.has_child(reference, MODIFIER_LIST));
            if has_modifiers || self.type_does_not_fit(tree, space)? {
                return Ok(());
            }
        }
        replace_with_single_space(tree, space, emitter);
        Ok(())
    }
}

impl Rule for ParameterListSpacingRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[VALUE_PARAMETER_LIST])
    }

    fn before_first_node(&mut self, config: &Config) {
        self.max_line_length = config.max_line_length();
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if tree.kind(node) != VALUE_PARAMETER_LIST {
            return Ok(());
        }
        let children: Vec<Node> = tree.children(node).collect();
        let has_no_comments = children
            .iter()
            .all(|child| !tree.is_part_of_comment(*child));
        for child in children {
            match tree.kind(child) {
                WHITE_SPACE => visit_space_in_list(tree, child, has_no_comments, emitter)?,
                COMMA => visit_comma(tree, child, emitter),
                VALUE_PARAMETER => {
                    visit_modifiers(tree, child, emitter)?;
                    self.visit_colon(tree, child, emitter)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}
