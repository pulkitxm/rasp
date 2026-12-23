use super::comment_wrapping::starts_trailing_comment;
use crate::config::{Config, IndentConfig};
use crate::engine::{Emitter, Rule};
use crate::ext::{Crash, Flow, OrCrash};
use crate::kind::{
    BINARY_EXPRESSION, CALL_EXPRESSION, CLOSING_QUOTE, COMMA, DOT, DOT_QUALIFIED_EXPRESSION, EQ,
    FUN, LITERAL_STRING_TEMPLATE_ENTRY, LONG_STRING_TEMPLATE_ENTRY, OPEN_QUOTE,
    OPERATION_REFERENCE, REFERENCE_EXPRESSION, REGULAR_STRING_PART, RETURN_KEYWORD, RPAR,
    SHORT_STRING_TEMPLATE_ENTRY, STRING_INTERPOLATION_PREFIX, STRING_TEMPLATE,
};
use crate::tree::{Node, Tree, utf16_len};

pub(super) const RAW_QUOTES: &str = "\"\"\"";

pub(super) fn is_space(character: char) -> bool {
    (character.is_whitespace() && character != '\u{85}') || matches!(character, '\u{1c}'..='\u{1f}')
}

pub(super) fn is_blank(text: &str) -> bool {
    text.chars().all(is_space)
}

fn margin_length(line: &str) -> usize {
    line.chars()
        .take_while(|character| is_space(*character))
        .count()
}

pub(super) fn split_margin(text: &str, limit: usize) -> (&str, &str) {
    let end = text
        .char_indices()
        .enumerate()
        .find(|(index, (_, character))| *index >= limit || !is_space(*character))
        .map_or(text.len(), |(_, (at, _))| at);
    text.split_at(end)
}

pub(super) fn has_mixed_margin<'a>(lines: impl Iterator<Item = &'a str> + Clone) -> bool {
    let lines = lines.filter(|line| !is_blank(line));
    let margin = common_margin(lines.clone());
    let mut characters = lines.flat_map(|line| line.chars().take(margin));
    let Some(first) = characters.next() else {
        return false;
    };
    characters.any(|character| character != first)
}

fn common_margin<'a>(lines: impl Iterator<Item = &'a str>) -> usize {
    lines
        .filter(|line| !is_blank(line))
        .map(margin_length)
        .min()
        .unwrap_or(0)
}

pub(super) fn has_newline_entry(tree: &Tree, template: Node) -> bool {
    tree.children(template)
        .any(|child| tree.kind(child) == LITERAL_STRING_TEMPLATE_ENTRY && tree.text(child) == "\n")
}

fn has_value(tree: &Tree, template: Node) -> bool {
    tree.children(template).any(|child| {
        matches!(
            tree.kind(child),
            SHORT_STRING_TEMPLATE_ENTRY | LONG_STRING_TEMPLATE_ENTRY
        )
    })
}

pub(super) fn is_followed_by(tree: &Tree, template: Node, call: &str) -> bool {
    tree.siblings(template)
        .find(|sibling| tree.kind(*sibling) != DOT)
        .is_some_and(|sibling| tree.kind(sibling) == CALL_EXPRESSION && tree.text(sibling) == call)
}

fn content_lines(text: &str) -> impl Iterator<Item = &str> + Clone {
    let content = text.split_once(RAW_QUOTES).map_or(text, |(_, rest)| rest);
    content
        .strip_suffix(RAW_QUOTES)
        .unwrap_or(content)
        .split('\n')
}

#[derive(Clone)]
struct Template {
    node: Node,
    version: u64,
    mixed: bool,
    indent: String,
    margin: usize,
    correct: bool,
    held: bool,
}

#[derive(Default)]
pub struct StringTemplateIndentRule {
    config: Option<IndentConfig>,
    current: Option<Template>,
    other: Option<(Node, u64)>,
    careful: bool,
}

struct Style<'a> {
    config: Option<&'a IndentConfig>,
    indent: &'a str,
    margin: usize,
    wrap: bool,
}

impl Rule for StringTemplateIndentRule {
    fn before_first_node(&mut self, config: &Config) {
        self.careful = config.careful;
        self.config = Some(config.indent_config()).filter(|config| !config.disabled);
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        if let Some(template) = tree
            .parent(node)
            .filter(|parent| tree.kind(*parent) == STRING_TEMPLATE)
            && tree.kind(node) != STRING_INTERPOLATION_PREFIX
        {
            let result = self.visit_part(tree, template, node, emitter);
            emitter.hold(false);
            result?;
        }
        if tree.kind(node) == REFERENCE_EXPRESSION && follows_multiline_template(tree, node) {
            visit_trim_indent(tree, node, self.careful, emitter)?;
        }
        Ok(())
    }
}

impl StringTemplateIndentRule {
    fn visit_part(
        &mut self,
        tree: &mut Tree,
        template: Node,
        node: Node,
        emitter: &mut Emitter,
    ) -> Flow {
        let Some(info) = self.analyze(tree, template, emitter)? else {
            return Ok(());
        };
        let (mixed, correct) = (info.mixed, info.correct);
        emitter.hold(info.held);
        if tree.kind(node) == OPEN_QUOTE {
            let indent = info.indent.clone();
            self.visit_opening_quote(tree, template, node, emitter)?;
            if !mixed {
                self.fix_line_after_opening_quotes(tree, template, node, &indent, emitter)?;
            }
            return Ok(());
        }
        if tree.is_kind(tree.next(node), CLOSING_QUOTE) {
            if !mixed {
                fix_line_before_closing_quotes(tree, template, node, emitter);
            }
            return Ok(());
        }
        if mixed {
            emitter.report(
                tree.start(template),
                "Indentation of multiline raw string literal should not contain both tab(s) and space(s)",
            );
            return Ok(());
        }
        if correct {
            return Ok(());
        }
        let info = info.clone();
        let style = Style {
            config: self.config.as_ref(),
            indent: &info.indent,
            margin: info.margin,
            wrap: false,
        };
        let found = visit_template(tree, template, &style, emitter)?;
        if (!found || emitter.drops_repeats())
            && let Some(current) = &mut self.current
        {
            current.correct = true;
        }
        Ok(())
    }

    fn analyze(
        &mut self,
        tree: &Tree,
        template: Node,
        emitter: &Emitter,
    ) -> Flow<Option<&Template>> {
        let known = self
            .current
            .as_ref()
            .is_some_and(|current| current.node == template && current.version == tree.version());
        if self.other == Some((template, tree.version())) {
            return Ok(None);
        }
        if !known {
            self.current = None;
            self.other = Some((template, tree.version()));
            if !has_newline_entry(tree, template)
                || !is_followed_by(tree, template, "trimIndent()")
                || (emitter.is_fixing() && self.careful && has_value(tree, template))
            {
                return Ok(None);
            }
            self.other = None;
            let text = tree.text(template);
            let lines = content_lines(&text);
            self.current = Some(Template {
                node: template,
                version: tree.version(),
                mixed: has_mixed_margin(lines.clone()),
                indent: self.template_indent(tree, template)?,
                margin: common_margin(lines),
                correct: false,
                held: self.careful && has_value(tree, template),
            });
        }
        Ok(self.current.as_ref())
    }

    fn template_indent(&self, tree: &Tree, template: Node) -> Flow<String> {
        let line_break =
            tree.prev_leaf_where(template, |leaf| tree.is_white_space_with_newline(leaf));
        let mut indent = line_break
            .map(|leaf| tree.leaf_text(leaf))
            .and_then(|text| text.rsplit('\n').next())
            .unwrap_or_default()
            .to_owned();
        if tree.prev_leaf(template) != line_break {
            indent.push_str(&self.config.as_ref().or_crash()?.indent);
        }
        Ok(indent)
    }

    fn visit_opening_quote(
        &self,
        tree: &mut Tree,
        template: Node,
        node: Node,
        emitter: &mut Emitter,
    ) -> Flow {
        let allowed = tree.is_white_space_with_newline(tree.prev_leaf(template))
            || tree.is_kind(tree.prev_code_leaf(template), RETURN_KEYWORD)
            || is_function_body_after_multiline_signature(tree, template);
        if !allowed
            && emitter.emit(
                tree.start(node),
                "Expected newline before multiline string template",
            )
        {
            let step = self.config.as_ref().map_or("", |config| &config.indent);
            let indent = tree.indent(tree.parent(template).or_crash()?) + step;
            tree.upsert_white_space_before(template, &indent);
        }
        Ok(())
    }

    fn fix_line_after_opening_quotes(
        &self,
        tree: &mut Tree,
        template: Node,
        node: Node,
        indent: &str,
        emitter: &mut Emitter,
    ) -> Flow {
        let next = tree.next_leaf(node).or_crash()?;
        if tree.text(next) == "\n" {
            return Ok(());
        }
        let content = tree.joined_text(
            tree.leaves(node)
                .take_while(|leaf| tree.text(*leaf) != "\n" && tree.kind(*leaf) != CLOSING_QUOTE),
        );
        let content = content.split('\n').next().unwrap_or_default();
        if !is_blank(content) {
            let style = Style {
                config: self.config.as_ref(),
                indent,
                margin: common_margin(content_lines(&tree.text(template))),
                wrap: true,
            };
            visit_template(tree, template, &style, emitter)?;
        } else if emitter.emit(
            tree.start(next),
            format!("Unexpected spacing '{content}' after opening quotes"),
        ) {
            tree.remove(next);
        }
        Ok(())
    }
}

fn visit_template(
    tree: &mut Tree,
    template: Node,
    style: &Style,
    emitter: &mut Emitter,
) -> Flow<bool> {
    let mut found = false;
    let mut child = tree.first(template);
    while let Some(node) = child {
        let line_start = tree.kind(node) != OPEN_QUOTE
            && tree.text(node) != "\n"
            && (is_line_feed(tree, tree.prev_leaf(node))
                || (style.wrap && tree.is_kind(tree.prev(node), OPEN_QUOTE)));
        if line_start {
            found |= fix_line(tree, node, style, emitter)?;
        }
        child = tree.next(node);
    }
    Ok(found)
}

fn is_line_feed(tree: &Tree, leaf: Option<Node>) -> bool {
    leaf.is_some_and(|leaf| tree.text(leaf) == "\n")
}

fn is_function_body_after_multiline_signature(tree: &Tree, template: Node) -> bool {
    tree.prev_code_leaf(template)
        .filter(|leaf| tree.kind(*leaf) == EQ && tree.is_kind(tree.parent(*leaf), FUN))
        .and_then(|leaf| tree.prev_code_leaf(leaf))
        .filter(|leaf| tree.kind(*leaf) == RPAR)
        .is_some_and(|leaf| tree.is_white_space_with_newline(tree.prev_leaf(leaf)))
}

fn follows_multiline_template(tree: &Tree, node: Node) -> bool {
    tree.text(node) == "trimIndent"
        && tree
            .parent(node)
            .and_then(|call| {
                tree.siblings_before(call)
                    .find(|sibling| tree.kind(*sibling) == STRING_TEMPLATE)
            })
            .is_some_and(|template| has_newline_entry(tree, template))
}

fn visit_trim_indent(tree: &mut Tree, node: Node, careful: bool, emitter: &mut Emitter) -> Flow {
    let Some(next) = tree
        .parent(node)
        .filter(|parent| tree.kind(*parent) == CALL_EXPRESSION)
        .and_then(|call| tree.next_leaf(tree.last_child_leaf_or_self(call)))
    else {
        return Ok(());
    };
    let parent = tree.parent(next);
    let allowed = tree.is_white_space_with_newline(next)
        || tree.kind(next) == COMMA
        || tree.is_kind(parent, DOT_QUALIFIED_EXPRESSION)
        || (tree.is_kind(parent, BINARY_EXPRESSION)
            && tree.is_kind(tree.next(next), OPERATION_REFERENCE));
    if allowed {
        return Ok(());
    }
    emitter.hold(careful && starts_trailing_comment(tree, Some(next)));
    let fix = emitter.emit(
        tree.start(next),
        "Expected newline after 'trimIndent' in a multiline string template",
    );
    emitter.hold(false);
    if fix {
        let indent = tree.indent(parent.or_crash()?);
        tree.upsert_white_space_before(next, &indent);
    }
    Ok(())
}

fn fix_line_before_closing_quotes(
    tree: &mut Tree,
    template: Node,
    node: Node,
    emitter: &mut Emitter,
) {
    if is_blank(&tree.text(node)) {
        return;
    }
    if emitter.emit(
        tree.end(node),
        "Missing newline before the closing quotes of the raw string literal",
    ) {
        let next = tree.next(node);
        let entry = new_literal_entry(tree, "\n");
        tree.add_child(template, entry, next);
    }
}

fn new_literal_entry(tree: &mut Tree, text: &str) -> Node {
    let entry = tree.new_composite(LITERAL_STRING_TEMPLATE_ENTRY);
    let part = tree.new_leaf(REGULAR_STRING_PART, text);
    tree.append(entry, part);
    entry
}

fn insert_literal_entry(tree: &mut Tree, node: Node, text: &str) {
    let entry = new_literal_entry(tree, text);
    tree.insert_before(node, entry);
}

fn fix_line(tree: &mut Tree, node: Node, style: &Style, emitter: &mut Emitter) -> Flow<bool> {
    let unexpected = style.config.or_crash()?.unexpected_indent_char();
    let text = tree.text(node);
    let closing_line = is_blank(&text) && tree.is_kind(tree.next_code_sibling(node), CLOSING_QUOTE);
    let actual = if closing_line {
        &*text
    } else {
        split_margin(&text, style.margin).0
    };
    let margin = if closing_line || style.margin > 0 || style.wrap {
        style.indent
    } else {
        ""
    };
    if actual.contains(unexpected) {
        let content = text
            .char_indices()
            .nth(style.margin)
            .and_then(|(at, _)| text.get(at..))
            .unwrap_or_default();
        let fixed = format!("{margin}{content}");
        fix_unexpected_character(tree, node, &fixed, style, emitter)?;
        return Ok(true);
    }
    let first_line = style.wrap && tree.is_kind(tree.prev(node), OPEN_QUOTE);
    if actual == margin && !first_line {
        return Ok(false);
    }
    fix_margin(tree, node, margin, first_line, style, emitter)?;
    Ok(true)
}

fn fix_unexpected_character(
    tree: &mut Tree,
    node: Node,
    fixed: &str,
    style: &Style,
    emitter: &mut Emitter,
) -> Flow {
    let part = tree
        .first(node)
        .filter(|part| {
            tree.kind(node) == LITERAL_STRING_TEMPLATE_ENTRY
                && tree.kind(*part) == REGULAR_STRING_PART
        })
        .or_crash()?;
    let config = style.config.or_crash()?;
    let text = tree.leaf_text(part);
    let (before, _) = text
        .split_once(config.unexpected_indent_char())
        .or_crash()?;
    if emitter.emit(
        tree.start(part) + utf16_len(before),
        format!(
            "Unexpected '{}' character(s) in margin of multiline string",
            config.unexpected_indent_char_description()
        ),
    ) {
        tree.replace_text_with(part, fixed);
    }
    Ok(())
}

fn fix_margin(
    tree: &mut Tree,
    node: Node,
    margin: &str,
    first_line: bool,
    style: &Style,
    emitter: &mut Emitter,
) -> Flow {
    let unexpected = style.config.or_crash()?.unexpected_indent_char();
    let text = tree.text(node);
    let content =
        text.trim_start_matches(|character| is_space(character) && character != unexpected);
    let old = text.strip_suffix(content).or_crash()?;
    let found = old.chars().count();
    let mut indent = margin.to_owned();
    if !tree.is_kind(tree.next(node), CLOSING_QUOTE) {
        indent.extend(old.chars().take(found.saturating_sub(style.margin)));
    }
    let expected = indent.chars().count();
    let fixed = format!("{indent}{content}");
    let start = tree.start(node);
    if first_line {
        if emitter.emit(
            start,
            format!(
                "Missing newline after opening quotes. Expected indent: {expected}. Found: {found}"
            ),
        ) {
            insert_literal_entry(tree, node, "\n");
            return replace_margin(tree, node, margin, &fixed);
        }
    } else if tree.kind(node) == CLOSING_QUOTE {
        if emitter.emit(
            start,
            format!(
                "Unexpected indent before closing quotes of raw string literal. Expected: {expected}. Found: {found}"
            ),
        ) {
            let part = tree.new_leaf(REGULAR_STRING_PART, &indent);
            tree.insert_before(node, part);
        }
    } else if emitter.emit(
        start,
        format!(
            "Unexpected indent inside raw string literal. Expected: {expected}. Found: {found}"
        ),
    ) {
        return replace_margin(tree, node, margin, &fixed);
    }
    Ok(())
}

fn replace_margin(tree: &mut Tree, node: Node, margin: &str, fixed: &str) -> Flow {
    if matches!(
        tree.kind(node),
        SHORT_STRING_TEMPLATE_ENTRY | LONG_STRING_TEMPLATE_ENTRY
    ) {
        if !margin.is_empty() {
            insert_literal_entry(tree, node, margin);
        }
        return Ok(());
    }
    if tree.text(node) == fixed {
        return Ok(());
    }
    let leaf = tree.first_child_leaf_or_self(node);
    if tree.kind(leaf) != REGULAR_STRING_PART {
        return Err(Crash);
    }
    tree.replace_text_with(leaf, fixed);
    Ok(())
}
