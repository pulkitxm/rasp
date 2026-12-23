use crate::engine::{Emitter, Rule};
use crate::ext::{Crash, Flow, OrCrash};
use crate::kind::{
    KDOC, KDOC_END, KDOC_LEADING_ASTERISK, KDOC_SECTION, KDOC_START, KDOC_TEXT, KindSet,
    WHITE_SPACE,
};
use crate::tree::{Node, Tree, utf16_len};

const CLOSING: &str = "*/";
const SPACE_BEFORE_CLOSING: &str =
    "Expected a single space before '*/' in a single-line KDoc comment";

#[derive(Default)]
pub struct KdocDelimiterRule;

pub(super) fn is_space(character: char) -> bool {
    (character.is_whitespace() && character != '\u{85}')
        || ('\u{1c}'..='\u{1f}').contains(&character)
}

fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

fn after_last_newline(text: &str) -> &str {
    text.rsplit_once('\n').map_or(text, |(_, last)| last)
}

fn is_multiline(tree: &Tree, node: Node) -> bool {
    tree.find_parent(node, KDOC)
        .is_some_and(|kdoc| tree.text_contains(kdoc, '\n'))
}

fn is_blank_section(tree: &Tree, section: Node) -> bool {
    tree.children(section).all(|child| match tree.kind(child) {
        WHITE_SPACE | KDOC_LEADING_ASTERISK => true,
        KDOC_TEXT => is_blank(tree.leaf_text(child)),
        _ => false,
    })
}

fn lacks_single_trailing_space(text: &str) -> bool {
    !text.ends_with(' ') || text.ends_with("  ")
}

fn aligned_indent(tree: &Tree, kdoc: Node) -> String {
    let mut indent = tree.indent_without_newline(kdoc);
    indent.push(' ');
    indent
}

fn replace_kdoc_text(tree: &mut Tree, node: Node, text: &str) -> Flow {
    if tree.kind(node) != KDOC_TEXT {
        return Err(Crash);
    }
    let block = tree.create_from_text(&format!("/**{text}*/")).or_crash()?;
    let new = tree
        .find_child(block, KDOC)
        .and_then(|kdoc| tree.find_child(kdoc, KDOC_SECTION))
        .and_then(|section| tree.find_child(section, KDOC_TEXT))
        .or_crash()?;
    tree.replace(node, new);
    Ok(())
}

fn visit_single_line_start(tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
    let Some(content) = tree
        .next_leaf(node)
        .filter(|leaf| tree.kind(*leaf) != KDOC_END)
    else {
        return Ok(());
    };
    let text = tree.leaf_text(content);
    if text.starts_with(' ') && !text.starts_with("  ") {
        return Ok(());
    }
    if emitter.emit(
        tree.start(content),
        "Expected a single space after '/**' in a single-line KDoc comment",
    ) {
        let text = format!(" {}", tree.leaf_text(content).trim_start_matches(' '));
        replace_kdoc_text(tree, content, &text)?;
    }
    Ok(())
}

fn visit_section(tree: &Tree, node: Node, emitter: &mut Emitter) -> Flow {
    if is_blank_section(tree, node) {
        let start = tree
            .parent(node)
            .and_then(|kdoc| tree.find_child(kdoc, KDOC_START))
            .or_crash()?;
        emitter.report(tree.end(start), "An empty KDoc comment is not allowed");
    }
    Ok(())
}

fn check_outer_empty_line(
    tree: &mut Tree,
    node: Node,
    space: Option<Node>,
    message: &'static str,
    emitter: &mut Emitter,
) -> bool {
    let Some(space) = space.filter(|space| tree.is_white_space_with_newline(*space)) else {
        return false;
    };
    if emitter.emit(tree.start(node), message) {
        tree.remove(space);
        tree.remove(node);
    }
    true
}

fn check_alignment(tree: &Tree, node: Node, emitter: &mut Emitter) {
    let actual = tree
        .prev_leaf_where(node, |leaf| tree.is_white_space(leaf))
        .map_or("", |space| after_last_newline(tree.leaf_text(space)));
    let expected = tree
        .find_parent(node, KDOC)
        .map_or_else(|| " ".to_owned(), |kdoc| aligned_indent(tree, kdoc));
    if actual != expected {
        emitter.report(
            tree.start(node),
            "Leading asterisk is not properly aligned with the first asterisk of the KDoc opening '/**'",
        );
    }
}

fn check_content(tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
    let Some(next) = tree.next(node) else {
        return Ok(());
    };
    let text = tree.text(next);
    if is_blank(&text) {
        let following = tree.next_leaf(next).or_crash()?;
        if tree.is_white_space_with_newline(following)
            && emitter.emit(
                tree.end(node),
                "An empty line in a KDoc comment should not contain trailing whitespace after the leading asterisk",
            )
        {
            tree.remove(next);
        }
    } else if !text.starts_with(' ')
        && emitter.emit(
            tree.end(node),
            "A leading asterisk in a KDoc comment should be followed by a single space",
        )
    {
        tree.upsert_white_space_before(next, " ");
    }
    Ok(())
}

fn check_consecutive_blank_lines(tree: &mut Tree, node: Node, emitter: &mut Emitter) {
    let is_empty_line = tree.is_white_space_with_newline(tree.next_leaf(node))
        && tree.is_white_space_with_newline(tree.prev_leaf(node));
    if !is_empty_line {
        return;
    }
    let previous = tree
        .siblings_before(node)
        .find(|sibling| !tree.is_white_space(*sibling));
    if tree.is_kind(previous, KDOC_LEADING_ASTERISK)
        && emitter.emit(tree.start(node), "Unexpected consecutive blank line")
    {
        if let Some(space) = tree.prev(node).filter(|prev| tree.is_white_space(*prev)) {
            tree.remove(space);
        }
        tree.remove(node);
    }
}

fn visit_leading_asterisk(tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
    let section = tree.find_parent(node, KDOC_SECTION).or_crash()?;
    if is_blank_section(tree, section) {
        return Ok(());
    }
    if node == tree.first_child_leaf_or_self(section) {
        let space = tree.next_leaf(node);
        let message = "No empty line expected after opening delimiter";
        if check_outer_empty_line(tree, node, space, message, emitter) {
            return Ok(());
        }
    }
    if node == tree.last_child_leaf_or_self(section) {
        let space = tree.prev_leaf(node);
        let message = "No empty line expected before closing delimiter";
        if check_outer_empty_line(tree, node, space, message, emitter) {
            return Ok(());
        }
    }
    check_alignment(tree, node, emitter);
    check_content(tree, node, emitter)?;
    check_consecutive_blank_lines(tree, node, emitter);
    Ok(())
}

fn visit_multiline_text(tree: &Tree, node: Node, emitter: &mut Emitter) -> Flow {
    let section = tree.find_parent(node, KDOC_SECTION).or_crash()?;
    if tree.first(section) == Some(node) {
        let start = tree
            .find_parent(node, KDOC)
            .and_then(|kdoc| tree.find_child(kdoc, KDOC_START))
            .or_crash()?;
        emitter.report(
            tree.end(start),
            "Opening '/**' of a multi-line KDoc comment should not be followed by any other text on the same line",
        );
        return Ok(());
    }
    let line_start = tree.prev_leaf_where(node, |leaf| {
        tree.is_white_space_with_newline(leaf)
            || tree.is_any_kind(leaf, &[KDOC_LEADING_ASTERISK, KDOC_START])
    });
    if tree.is_white_space(line_start) {
        emitter.report(
            tree.start(node),
            "Each line of a multi-line KDoc comment should start with a leading asterisk",
        );
    }
    Ok(())
}

fn visit_single_line_text(tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
    let Some(end) = tree
        .next_leaf(node)
        .filter(|leaf| tree.kind(*leaf) == KDOC_END)
    else {
        return Ok(());
    };
    let Some(asterisks) = tree
        .leaf_text(end)
        .strip_suffix(CLOSING)
        .filter(|asterisks| asterisks.ends_with('*'))
    else {
        return Ok(());
    };
    let text = tree.leaf_text(node);
    let trimmed = text.trim_end_matches(' ');
    let replacement = if asterisks != "*" {
        format!("{text}{asterisks} ")
    } else if !text.ends_with(' ') && text.matches('*').count() % 2 == 1 {
        format!("{trimmed}* ")
    } else if lacks_single_trailing_space(text) {
        format!("{trimmed} ")
    } else {
        return Ok(());
    };
    if emitter.emit(tree.end(end) - utf16_len(CLOSING), SPACE_BEFORE_CLOSING) {
        replace_kdoc_text(tree, node, &replacement)?;
    }
    Ok(())
}

fn lone_trailing_asterisk(tree: &Tree, section: Node) -> Option<(Node, Node)> {
    let text = tree.last_child_leaf_or_self(section);
    if tree.kind(text) != KDOC_TEXT || !is_blank(tree.leaf_text(text)) {
        return None;
    }
    tree.prev(text)
        .filter(|prev| tree.kind(*prev) == KDOC_LEADING_ASTERISK)
        .map(|asterisk| (asterisk, text))
}

fn visit_multiline_end(tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
    let previous = tree.prev(node).or_crash()?;
    if tree.kind(previous) == KDOC_SECTION {
        if let Some((asterisk, text)) = lone_trailing_asterisk(tree, previous) {
            if emitter.emit(
                tree.start(asterisk),
                "Unexpected leading asterisk followed by Closing '*/' om same line",
            ) {
                tree.remove(asterisk);
                tree.remove(text);
            }
        } else if !is_blank(&tree.text(previous)) {
            emitter.report(
                tree.start(node),
                "Closing '*/' of a multi-line KDoc comment should not be preceded by any other text on the same line",
            );
        }
        return Ok(());
    }
    if !tree.is_white_space_with_newline(previous) {
        return Ok(());
    }
    let kdoc = tree.parent(node).or_crash()?;
    let expected = aligned_indent(tree, kdoc);
    let text = tree.leaf_text(previous);
    let actual = after_last_newline(text);
    if actual == expected {
        return Ok(());
    }
    let prefix = text.strip_suffix(actual).or_crash()?;
    if emitter.emit(
        tree.start(previous) + utf16_len(prefix),
        "Closing '*/' should align with the leading asterisks of the KDoc comment",
    ) {
        let text = format!("{prefix}{expected}");
        tree.replace_text_with(previous, &text);
    }
    Ok(())
}

fn visit_single_line_end(tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
    if tree.is_kind(tree.prev_leaf(node), KDOC_START) {
        return Ok(());
    }
    if tree.leaf_text(node) != CLOSING {
        if emitter.emit(
            tree.start(node),
            "Unexpected '*' before closing delimiter '*/' in a single-line KDoc comment",
        ) {
            tree.replace_text_with(node, CLOSING);
        }
        return Ok(());
    }
    let previous = tree.prev(node).or_crash()?;
    if lacks_single_trailing_space(&tree.text(previous))
        && emitter.emit(tree.start(node), SPACE_BEFORE_CLOSING)
    {
        let last = tree.last_child_leaf_or_self(previous);
        let text = format!("{} ", tree.leaf_text(last).trim_end_matches(' '));
        replace_kdoc_text(tree, last, &text)?;
    }
    Ok(())
}

impl Rule for KdocDelimiterRule {
    fn kinds(&self) -> KindSet {
        KindSet::new(&[
            KDOC_START,
            KDOC_SECTION,
            KDOC_LEADING_ASTERISK,
            KDOC_TEXT,
            KDOC_END,
        ])
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        match tree.kind(node) {
            KDOC_START if !is_multiline(tree, node) => visit_single_line_start(tree, node, emitter),
            KDOC_SECTION => visit_section(tree, node, emitter),
            KDOC_LEADING_ASTERISK => visit_leading_asterisk(tree, node, emitter),
            KDOC_TEXT if is_multiline(tree, node) => visit_multiline_text(tree, node, emitter),
            KDOC_TEXT => visit_single_line_text(tree, node, emitter),
            KDOC_END if is_multiline(tree, node) => visit_multiline_end(tree, node, emitter),
            KDOC_END => visit_single_line_end(tree, node, emitter),
            _ => Ok(()),
        }
    }
}
