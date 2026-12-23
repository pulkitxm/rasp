//! Less-specific printing: variable declarations, mixins, lookups, guards.

use oxc_css_parser::ast::{
    ComponentValue, LessCondition, LessConditionalQualifiedRule, LessDetachedRuleset, LessExtend,
    LessExtendList, LessExtendRule, LessMixinArgument, LessMixinCall, LessMixinDefinition,
    LessMixinName, LessNamespaceValue, LessNamespaceValueCallee, LessVariableDeclaration,
};
use oxc_formatter_core::{
    builders::{
        block_indent, group, hard_line_break, indent, soft_line_break_or_space,
        soft_line_indent_or_space, space, text,
    },
    write,
};
use oxc_span::Span;

use crate::{
    comments::{
        self, BlockCommentAfter, FormatCommentBeforeContent, comment_is_own_line,
        last_line_has_inline_comment, write_whole_text,
    },
    format::to_span,
    print::{
        CssFormatter, format_with, has_comments_between,
        scss::{top_level_value_breaks_hard, write_top_level_list_element},
        selector::{self, SelectorListStyle},
        selector_text,
        statement::{
            end_with_semicolon, params_region_end, write_block, write_terminator_tail_comments,
            write_verbatim_prelude_rule,
        },
        trim, trim_end,
        value::{self, ValueContext},
        value_tree::{self, Place},
    },
};

/// `@name: value`. Returns `true` when the caller should append `;`.
pub(super) fn write_less_variable_declaration<'a>(
    decl: &LessVariableDeclaration<'a>,
    f: &mut CssFormatter<'_, 'a>,
) -> bool {
    let source = f.context().source_text();
    // Prettier's `shouldPrecededBySoftline` matches `css-decl` only,
    // never atrule-variables; see `ValueContext::no_leading_softline`.
    let value_ctx = ValueContext { no_leading_softline: true, ..ValueContext::default() };
    write!(f, "@");
    let name_span = to_span(decl.name.name.span());
    write!(f, text(source.text_for(&name_span)));
    let colon_end = decl.colon_span.end;
    // Inline comments around the colon make postcss-less treat this as a plain at-rule:
    // the raw text is kept and the block loses its `;`.
    let value_start = decl.value.span().start;
    let inline_before_colon = f.context().comments().iter_before(colon_end).any(|c| c.inline);
    let inline_after_colon = f
        .context()
        .comments()
        .iter_before(value_start)
        .any(|c| c.inline && c.span.start >= colon_end);
    let indented = if inline_before_colon {
        let _ = f.context().comments().take_before(value_start);
        let raw = source.slice_range(name_span.end, value_start);
        write!(f, text(trim_end(raw)));
        if let ComponentValue::LessDetachedRuleset(ruleset) = &decl.value {
            // Plain at-rule semantics: props are lowercased, no `;`
            if last_line_has_inline_comment(raw.trim_ascii_end()) {
                write!(f, hard_line_break());
            } else {
                write!(f, space());
            }
            write_block(&ruleset.block, f);
            return false;
        }
        if last_line_has_inline_comment(raw.trim_ascii_end()) {
            write!(f, hard_line_break());
        } else {
            write!(f, space());
        }
        false
    } else if inline_after_colon {
        // Inline comment AFTER the colon only: still a variable;
        // the comment and line structure are kept (`@var: // c\n{`),
        // and a plain value continues one level under the name (Prettier's at-rule params indent).
        // A detached ruleset keeps its `{` under the name.
        value::write_colon(decl.colon_span.start, f);
        write!(f, space());
        !matches!(&decl.value, ComponentValue::LessDetachedRuleset(_))
            && !top_level_value_breaks_hard(&decl.value, value_ctx, f)
    } else {
        value::write_colon(decl.colon_span.start, f);
        write!(f, space());
        false
    };
    let body = format_with(move |f: &mut CssFormatter<'_, 'a>| {
        if inline_after_colon {
            for &comment in f.context().comments().take_before(value_start) {
                write!(f, FormatCommentBeforeContent::new(comment, BlockCommentAfter::HardLine));
            }
        }
        let value_end = start_of_last_comments(params_region_end(None, decl.span.end, f), f);
        let is_written = !matches!(&decl.value, ComponentValue::LessDetachedRuleset(_))
            && (!decl.value_is_raw
                || settles_as_a_value(source.slice_range(value_start, value_end)))
            && value_tree::write_value(
                Span::new(value_start, value_end),
                Place::LessVariable,
                None,
                f,
            );
        if is_written {
            return;
        }
        if decl.value_is_raw {
            // less.js `permissiveValue` text: `@{name}` substitutes these bytes as written,
            // so re-spacing would change what it compiles to
            value::write_verbatim_value(to_span(decl.value.span()), f);
        } else {
            write_top_level_list_element(&decl.value, value_ctx, f);
        }
    });
    if indented {
        // No `dedent` unlike `write_declaration`: the value opens no indent of its own (`no_leading_softline`)
        write!(f, indent(&body));
    } else {
        write!(f, body);
    }
    let end = end_with_semicolon(decl.span.end, f);
    let comments = f.context().comments().take_before(end);
    if let ComponentValue::LessDetachedRuleset(_) = &decl.value
        && !comments.iter().any(|comment| comment.inline)
    {
        write!(f, ";");
        for &comment in comments {
            if comment_is_own_line(comment, source) {
                write!(f, hard_line_break());
            } else {
                write!(f, space());
            }
            comments::write_comment_text(comment, f);
        }
        return false;
    }
    for (i, &comment) in comments.iter().enumerate() {
        if i > 0 || comment.inline {
            write!(f, space());
        }
        comments::write_comment_text(comment, f);
        if comment.inline {
            write!(f, hard_line_break());
        }
    }
    if comments.last().is_some_and(|comment| !comment.inline) {
        write!(f, space());
    }
    true
}

fn start_of_last_comments(end: u32, f: &CssFormatter<'_, '_>) -> u32 {
    let source = f.context().source_text();
    let mut start = None;
    let mut previous = 0;
    for comment in f.context().comments().iter_before(end) {
        let follows = !comment.inline
            && start.is_some()
            && source.bytes_range(previous, comment.span.start).trim_ascii().is_empty();
        if !follows {
            start = (!comment.inline).then_some(comment.span.start);
        }
        previous = comment.span.end;
    }
    let is_last = previous > 0 && source.bytes_range(previous, end).trim_ascii().is_empty();
    start.filter(|_| is_last).unwrap_or(end)
}

pub(super) fn write_raw_value(span: Span, f: &mut CssFormatter<'_, '_>) {
    let settles = settles_as_a_value(f.context().source_text().text_for(&span));
    if !settles || !value_tree::write_value(span, Place::LessVariable, None, f) {
        value::write_verbatim_value(span, f);
    }
}

fn settles_as_a_value(raw: &str) -> bool {
    let is_sign_alone = raw.starts_with(['+', '-']) && raw[1..].starts_with([' ', '\t', '\n']);
    let mut follows_an_empty_line = false;
    let calls_a_mixin = raw.lines().skip(1).map(str::trim_ascii).any(|line| {
        let call = line.split([';', ' ']).next().unwrap_or(line);
        let calls = follows_an_empty_line && call.starts_with(['.', '#']) && call.contains('(');
        follows_an_empty_line = line.is_empty();
        calls
    });
    !is_sign_alone && !calls_a_mixin && !raw.contains("++")
}

fn write_mixin_name<'a>(name: &LessMixinName<'a>, f: &mut CssFormatter<'_, 'a>) {
    let source = f.context().source_text();
    let span = to_span(name.span());
    write!(f, text(source.text_for(&span)));
}

/// `.mixin(@params...) when (guard) { ... }`.
/// Prettier reads the prelude with postcss-selector-parser: the name and `when` are words joined by one space,
/// the parameter list is a token printed raw apart from number/string adjustments
/// (its spacing, `;` separators and line breaks survive), and any comment makes it verbatim.
/// Ours keeps that verbatim layout but still adjusts numbers/strings.
/// `LessMixinParameters` is structured, so the parameters COULD break on width instead.
pub(super) fn write_less_mixin_definition<'a>(
    def: &LessMixinDefinition<'a>,
    f: &mut CssFormatter<'_, 'a>,
) {
    let source = f.context().source_text();
    let start = def.name.span().start;
    let end = def.block.span.start;
    let has_comments = has_comments_between(start, end, f);
    let prelude = source.slice_range(start, end).trim_ascii_end();
    if has_comments || has_parenthesis_behind_comma(prelude) {
        write_verbatim_prelude_rule(start, &def.block, f);
        return;
    }
    write_word_lists(prelude, f);
    write!(f, space());
    write_block(&def.block, f);
}

/// `selector when (guard) { ... }` — a `css-rule` in Prettier: the selector list,
/// the guard, the block, and NO trailing `;`.
/// Same verbatim bail-out on comments as a mixin definition.
pub(super) fn write_less_conditional_qualified_rule<'a>(
    rule: &LessConditionalQualifiedRule<'a>,
    f: &mut CssFormatter<'_, 'a>,
) {
    let source = f.context().source_text();
    let start = rule.span.start;
    let end = rule.block.span.start;
    let has_comments = has_comments_between(start, end, f);
    let guard = trim_end(source.slice_range(rule.selector.span().end, end));
    if has_comments || has_parenthesis_behind_comma(guard) {
        write_verbatim_prelude_rule(start, &rule.block, f);
        return;
    }
    let (first, rest) = guard.split_at(comma_outside_parentheses(guard).unwrap_or(guard.len()));
    selector::write_guarded_selector_list(&rule.selector, first, f);
    if let Some(rest) = rest.strip_prefix(',') {
        write!(f, [",", hard_line_break()]);
        write_word_lists(rest, f);
    }
    write!(f, space());
    write_block(&rule.block, f);
}

/// Prettier's selector parser gives up at a `(` behind a comma, and the text prints as it stands.
fn has_parenthesis_behind_comma(raw: &str) -> bool {
    let mut rest = raw;
    while let Some(comma) = comma_outside_parentheses(rest) {
        rest = rest[comma + 1..].trim_ascii_start();
        if rest.starts_with('(') {
            return true;
        }
    }
    false
}

fn comma_outside_parentheses(raw: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut quote = None;
    let mut is_escaped = false;
    raw.bytes().position(|byte| {
        match byte {
            _ if is_escaped => is_escaped = false,
            b'\\' => is_escaped = true,
            _ if quote.is_some() => quote = quote.filter(|&quote| quote != byte),
            b'"' | b'\'' => quote = Some(byte),
            b'(' | b'{' => depth += 1,
            b')' | b'}' => depth = depth.saturating_sub(1),
            _ => return byte == b',' && depth == 0,
        }
        false
    })
}

/// To Prettier, the conditions of a guard are a list of selectors.
fn write_word_lists<'a>(raw: &'a str, f: &mut CssFormatter<'_, 'a>) {
    let mut rest = raw;
    while let Some(comma) = comma_outside_parentheses(rest) {
        write_words(&rest[..comma], f);
        write!(f, [",", hard_line_break()]);
        rest = &rest[comma + 1..];
    }
    write_words(rest.trim_ascii_start(), f);
}

fn write_words<'a>(raw: &'a str, f: &mut CssFormatter<'_, 'a>) {
    let body = format_with(|f: &mut CssFormatter<'_, 'a>| {
        for word in words(raw) {
            write_word(word, f);
        }
    });
    let nodes: usize = words(raw).map(Word::nodes).sum();
    if nodes > 2 {
        write!(f, group(&indent(&body)));
    } else {
        write!(f, group(&body));
    }
}

#[derive(Clone, Copy)]
pub(super) struct Word<'a> {
    text: &'a str,
    is_spaced: bool,
    is_combinator: bool,
}

impl Word<'_> {
    fn nodes(self) -> usize {
        if self.is_combinator {
            return 1;
        }
        let starts = |byte| matches!(byte, b'.' | b'#');
        let mut depth = 0usize;
        let mut nodes = usize::from(self.is_spaced);
        if !self.text.starts_with(['.', '#', '(']) {
            nodes += 1;
        }
        for byte in self.text.bytes() {
            match byte {
                b'(' => depth += 1,
                b')' => depth = depth.saturating_sub(1),
                _ => nodes += usize::from(depth == 0 && starts(byte)),
            }
        }
        nodes
    }
}

pub(super) fn write_word<'a>(word: Word<'a>, f: &mut CssFormatter<'_, 'a>) {
    if word.is_spaced {
        write!(f, soft_line_break_or_space());
    }
    value::write_adjusted_whole_text(word.text, f);
    if word.is_combinator {
        write!(f, space());
    }
}

pub(super) fn words(raw: &str) -> impl Iterator<Item = Word<'_>> {
    let mut rest = raw;
    let mut follows_combinator = false;
    std::iter::from_fn(move || {
        let trimmed = rest.trim_ascii_start();
        if trimmed.is_empty() {
            return None;
        }
        let is_combinator = trimmed.starts_with(['>', '+', '~']);
        let is_spaced = (is_combinator || trimmed.len() < rest.len()) && !follows_combinator;
        let length = if is_combinator { 1 } else { word_length(trimmed) };
        let (text, after) = trimmed.split_at(length);
        rest = after;
        follows_combinator = is_combinator;
        Some(Word { text, is_spaced, is_combinator })
    })
}

fn word_length(text: &str) -> usize {
    let mut depth = 0usize;
    let mut quote = None;
    let mut is_escaped = false;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            _ if is_escaped => is_escaped = false,
            b'\\' => is_escaped = true,
            _ if quote.is_some() => {
                if quote == Some(byte) {
                    quote = None;
                }
            }
            b'"' | b'\'' => quote = Some(byte),
            b'(' | b'{' => depth += 1,
            b')' | b'}' => depth = depth.saturating_sub(1),
            b'>' | b'+' | b'~' if depth == 0 => return at,
            _ if depth == 0 && byte.is_ascii_whitespace() => return at,
            _ => {}
        }
    }
    text.len()
}

fn is_raw_call(raw: &str) -> bool {
    let Some(open) = raw.find('(') else { return false };
    let arguments = &raw[open + 1..];
    let end = arguments.find(')').unwrap_or(arguments.len());
    raw[..open].contains(|c: char| c.is_ascii_whitespace())
        && arguments[..end].contains(['\n', '"', '\'', '(', '/', '\\'])
}

/// Statement-position `.mixin(args);` — a `mixin` at-rule in Prettier, whose
/// params are re-parsed as a SELECTOR (parser-postcss.js) and printed raw:
/// argument spacing is preserved and a long call never breaks on width.
///
/// NOTE: `oxc-css-parser` gives a structured `LessMixinCall` with callee + args,
/// so a structured printer (argument list, width-breaking) is possible.
/// We follow Prettier's verbatim contract so `.mixin(  @a , @b  )` etc, survive intact.
pub(super) fn write_less_mixin_call_statement<'a>(
    call: &LessMixinCall<'a>,
    f: &mut CssFormatter<'_, 'a>,
) {
    let source = f.context().source_text();
    let span = call.span;
    let tail_end = end_with_semicolon(span.end, f);
    let end = match &call.important {
        Some(important) => important.span.start,
        None if tail_end > span.end => tail_end - 1,
        None => span.end,
    };
    let raw = trim_end(source.slice_range(span.start, end));
    let tail = start_of_last_comments(end, f);
    let comments = f.context().comments().take_before(end);
    let ends_with_line_comment = comments.last().is_some_and(|comment| {
        comment.inline && source.slice_range(comment.span.end, end).trim_ascii().is_empty()
    });
    if let Some(first) = comments.first() {
        let name = trim_end(source.slice_range(span.start, first.span.start));
        let rest = trim_end(source.slice_range(first.span.start, end));
        if first.inline || name.contains('(') || tail != first.span.start {
            write!(f, text(raw));
        } else {
            write!(f, [text(name), text(rest)]);
        }
    } else if (call.important.is_some() || tail_end != span.end + 1)
        && is_raw_call(raw)
        && let Some(open) = raw.find('(')
    {
        write!(f, [text(raw[..open].trim_ascii_end()), space()]);
        value::write_adjusted_verbatim(&raw[open..], f);
    } else if is_raw_call(raw) {
        write!(f, text(raw));
    } else {
        write_words(raw, f);
    }
    if let Some(important) = &call.important {
        if ends_with_line_comment {
            write!(f, hard_line_break());
        }
        value::write_trailing_important(important, f);
    } else if is_raw_call(raw) && !ends_with_line_comment {
        write!(f, ";");
    }
    // A comment before the `;` is outside the call's span: unclaimed, the statement would drop it
    write_terminator_tail_comments(span.end, f);
}

/// `.mixin(args) !important` in VALUE / namespace-callee position only
/// (statement position goes through `write_less_mixin_call_statement`).
fn write_less_mixin_call<'a>(call: &LessMixinCall<'a>, f: &mut CssFormatter<'_, 'a>) {
    let source = f.context().source_text();
    if has_comments_between(call.span.start, call.span.end, f) {
        value::write_verbatim(to_span(call.span), f);
        return;
    }
    for child in call.callee.children {
        if let Some(combinator) = &child.combinator {
            let span = to_span(combinator.span);
            write!(f, [space(), text(source.text_for(&span)), space()]);
        }
        write_mixin_name(&child.name, f);
    }
    if let Some(args) = &call.args {
        write!(f, "(");
        let separator: &str = if args.is_comma_separated { ", " } else { "; " };
        for (i, arg) in args.args.iter().enumerate() {
            if i > 0 {
                write!(f, text(separator));
            }
            match arg {
                LessMixinArgument::Named(named) => {
                    let span = to_span(named.name.span());
                    write!(f, text(source.text_for(&span)));
                    value::write_colon(named.colon_span.start, f);
                    write!(f, space());
                    value::write_component_value(&named.value, ValueContext::default(), f);
                }
                LessMixinArgument::Value(value) => {
                    value::write_component_value(value, ValueContext::default(), f);
                }
                LessMixinArgument::Variadic(variadic) => {
                    let span = to_span(variadic.name.span());
                    write!(f, [text(source.text_for(&span)), "..."]);
                }
            }
        }
        write!(f, ")");
    }
    if let Some(important) = &call.important {
        value::write_trailing_important(important, f);
    }
}

fn write_less_condition<'a>(condition: &LessCondition<'a>, f: &mut CssFormatter<'_, 'a>) {
    let source = f.context().source_text();
    match condition {
        LessCondition::Binary(binary) => {
            write_less_condition(&binary.left, f);
            let op_span = to_span(binary.op.span);
            // A comment before the operator trails the left side
            value::flush_trailing_value_comments(op_span.start, f);
            write!(f, [space(), text(source.text_for(&op_span)), space()]);
            write_less_condition(&binary.right, f);
        }
        LessCondition::Negated(negated) => {
            write!(f, ["not", space()]);
            write_less_condition(&negated.condition, f);
        }
        LessCondition::Parenthesized(paren) => {
            write!(f, "(");
            write_less_condition(&paren.condition, f);
            value::flush_trailing_value_comments(to_span(paren.span).end - 1, f);
            write!(f, ")");
        }
        LessCondition::Value(value) => {
            value::write_list_element(value, ValueContext::default(), f);
        }
    }
}

/// `.mixin(args)[@lookup][...]` / `@var[lookup]`
fn write_less_namespace_value<'a>(
    namespace: &LessNamespaceValue<'a>,
    f: &mut CssFormatter<'_, 'a>,
) {
    let source = f.context().source_text();
    if has_comments_between(namespace.span.start, namespace.span.end, f) {
        value::write_verbatim(to_span(namespace.span), f);
        return;
    }
    match &namespace.callee {
        LessNamespaceValueCallee::LessMixinCall(call) => {
            write_less_mixin_call(call, f);
        }
        LessNamespaceValueCallee::LessVariable(variable) => {
            let span = to_span(variable.span());
            write!(f, text(source.text_for(&span)));
        }
    }
    for lookup in namespace.lookups.lookups {
        write!(f, "[");
        if let Some(name) = &lookup.name {
            let span = to_span(name.span());
            write!(f, text(source.text_for(&span)));
        }
        write!(f, "]");
    }
}

/// `{ ... }` detached ruleset as a value.
/// Property names inside keep their case (Prettier checks the enclosing `variable` at-rule).
fn write_less_detached_ruleset<'a>(
    ruleset: &LessDetachedRuleset<'a>,
    f: &mut CssFormatter<'_, 'a>,
) {
    // Block comments before `{` stay inline; `//` ends its line.
    let block_start = ruleset.block.span.start;
    for &comment in f.context().comments().take_before(block_start) {
        write!(f, FormatCommentBeforeContent::new(comment, BlockCommentAfter::Space));
    }
    let was = f.context().in_less_detached().replace(true);
    write_block(&ruleset.block, f);
    f.context().in_less_detached().set(was);
}

/// Statement-position `&:extend(.a, .b)`.
/// Several selectors always stand on lines of their own.
/// Prettier fails on a comment between the parentheses: the text stays as it stands.
pub(super) fn write_less_extend_rule<'a>(rule: &LessExtendRule<'a>, f: &mut CssFormatter<'_, 'a>) {
    write!(f, "&");
    if let Some(suffix) = &rule.nesting_selector.suffix {
        selector::write_interpolable_ident(suffix, f);
    }
    // The parser takes `extend` only as written
    write!(f, ":extend");
    let (from, end) = (to_span(rule.nesting_selector.span()).end, rule.span.end - 1);
    let source = f.context().source_text().slice_range(from, end);
    let selector = source.split_once('(').map_or("", |(_, selector)| selector);
    if f.context().comments().iter_before(end).next().is_some() {
        f.context().comments().take_before(end);
        write!(f, "(");
        write_whole_text(selector, f);
        write!(f, ")");
        return;
    }
    if let Some(selectors) = selector_text::parse(trim(selector), f.allocator()) {
        let list = format_with(|f: &mut CssFormatter<'_, 'a>| {
            selector_text::write_parsed_list(selectors, SelectorListStyle::Hard, f);
        });
        if selectors.len() > 1 {
            write!(f, ["(", block_indent(&list), ")"]);
        } else {
            write!(f, ["(", list, ")"]);
        }
        return;
    }
    selector::write_pseudo_args_group(
        |f| write_less_extend_list(&rule.extend, rule.span.end - 1, f),
        f,
    );
}

/// The `:extend(...)` argument list, shared by both positions:
/// selectors joined by `,` + breakable space.
/// `r_paren`: the closing `)`, bounding the comments that trail the last selector.
pub(super) fn write_less_extend_list<'a>(
    list: &LessExtendList<'a>,
    r_paren: u32,
    f: &mut CssFormatter<'_, 'a>,
) {
    for (i, extend) in list.elements.iter().enumerate() {
        if i > 0 {
            write!(f, ",");
            write!(f, soft_line_break_or_space());
        }
        write_less_extend(extend, f);
    }
    // The comments before the `)` trail the last selector
    value::flush_trailing_value_comments(r_paren, f);
}

fn write_less_extend<'a>(extend: &LessExtend<'a>, f: &mut CssFormatter<'_, 'a>) {
    let Some(all) = &extend.all else {
        selector::write_complex_selector(&extend.selector, f);
        return;
    };
    // `all` acts as one more descendant term of the selector
    // (Prettier's selector parser absorbs it into the selector-root):
    // it breaks together with the selector, at the same +2.
    let body = format_with(|f: &mut CssFormatter<'_, 'a>| {
        selector::write_complex_selector(&extend.selector, f);
        // A comment before `all` trails the selector
        value::flush_trailing_value_comments(to_span(all.span).start, f);
        write!(f, soft_line_indent_or_space(&text("all")));
    });
    write!(f, group(&body));
}

/// `value` of a ComponentValue that is Less-specific; returns false if not handled.
pub(super) fn write_less_component_value<'a>(
    value: &ComponentValue<'a>,
    f: &mut CssFormatter<'_, 'a>,
) -> bool {
    match value {
        ComponentValue::LessMixinCall(call) => write_less_mixin_call(call, f),
        ComponentValue::LessNamespaceValue(namespace) => write_less_namespace_value(namespace, f),
        ComponentValue::LessDetachedRuleset(ruleset) => write_less_detached_ruleset(ruleset, f),
        ComponentValue::LessCondition(condition) => write_less_condition(condition, f),
        _ => return false,
    }
    true
}
