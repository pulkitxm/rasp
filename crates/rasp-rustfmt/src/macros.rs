/*! Ported from `src/tools/rustfmt/src/macros.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::borrow::Cow;
use std::collections::HashMap;

use crate::bug;
use crate::syntax::ast;
use crate::syntax::ast::token::{Delimiter, Token, TokenKind};
use crate::syntax::ast::tokenstream::{TokenStream, TokenStreamIter, TokenTree};
use crate::syntax::pretty;
use crate::syntax::span::{BytePos, DUMMY_SP, Ident, Span, Symbol};

use crate::Channel;
use crate::comment::{
    CharClasses, FindUncommented, FullCodeCharKind, LineClasses, contains_comment,
};
use crate::config::options::SeparatorTactic;
use crate::config::{Config, StyleEdition};
use crate::expr::{RhsAssignKind, rewrite_array, rewrite_assign_rhs};
use crate::header::{HeaderPart, format_header};
use crate::joins::{reads_tokens, same_exact_tokens, shows_their_text};
use crate::lists::{ListFormatting, itemize_list, write_list};
use crate::overflow;
use crate::parse::macros::cfg_select::{CfgSelectFormatPredicate, parse_cfg_select_arms};
use crate::parse::macros::lazy_static::parse_lazy_static;
use crate::parse::macros::{ParsedMacroArgs, parse_expr, parse_macro_args};
use crate::rewrite::{
    MacroErrorKind, Rewrite, RewriteContext, RewriteError, RewriteErrorExt, RewriteResult,
};
use crate::shape::{Indent, Shape};
use crate::spanned::Spanned;
use crate::utils::{
    filtered_str_fits, indent_next_line, is_empty_line, mk_sp, remove_trailing_white_spaces,
    rewrite_ident, trim_left, trim_left_preserve_layout,
};
use crate::verify::{changed_token, same_floats, same_macro_tokens};
use crate::visitor::FmtVisitor;

const FORCED_BRACKET_MACROS: &[&str] = &["vec!"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MacroPosition {
    Item,
    Statement,
    Expression,
    Pat,
}

#[derive(Debug)]
pub(crate) enum MacroArg {
    Expr(Box<ast::Expr>),
    Ty(Box<ast::Ty>),
    Pat(Box<ast::Pat>),
    Item(Box<ast::Item>),
    Keyword(Ident, Span),
}

impl MacroArg {
    pub(crate) fn is_item(&self) -> bool {
        matches!(self, MacroArg::Item(..))
    }
}

impl Rewrite for ast::Item {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        let mut visitor = crate::visitor::FmtVisitor::from_context(context);
        visitor.block_indent = shape.indent;
        visitor.last_pos = self.span().lo();
        visitor.visit_item(self);
        Ok(visitor.buffer.clone())
    }
}

impl Rewrite for MacroArg {
    fn rewrite(&self, context: &RewriteContext<'_>, shape: Shape) -> Option<String> {
        self.rewrite_result(context, shape).ok()
    }

    fn rewrite_result(&self, context: &RewriteContext<'_>, shape: Shape) -> RewriteResult {
        match *self {
            MacroArg::Expr(ref expr) => expr.rewrite_result(context, shape),
            MacroArg::Ty(ref ty) => ty.rewrite_result(context, shape),
            MacroArg::Pat(ref pat) => pat.rewrite_result(context, shape),
            MacroArg::Item(ref item) => item.rewrite_result(context, shape),
            MacroArg::Keyword(ident, _) => Ok(ident.name.to_string()),
        }
    }
}

fn rewrite_macro_name(context: &RewriteContext<'_>, path: &ast::Path) -> String {
    if let [segment] = path.segments.as_slice() {
        format!("{}!", rewrite_ident(context, segment.ident))
    } else {
        format!("{}!", pretty::path_to_string(path))
    }
}

fn return_macro_parse_failure_fallback(
    context: &RewriteContext<'_>,
    indent: Indent,
    position: MacroPosition,
    span: Span,
) -> RewriteResult {
    context.macro_rewrite_failure.replace(true);
    keep_macro(context, indent, position, span, false)
}

fn keep_macro(
    context: &RewriteContext<'_>,
    indent: Indent,
    position: MacroPosition,
    span: Span,
    has_parsed: bool,
) -> RewriteResult {
    let snippet = context.snippet(span);
    let trimmed = has_parsed
        .then(|| {
            snippet
                .lines()
                .map(str::trim_end)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .filter(|trimmed| same_macro_tokens(snippet, trimmed, &Config::default()));
    let snippet = trimmed.as_deref().unwrap_or(snippet);
    let is_like_block_indent_style = snippet.lines().last().is_some_and(|closing_line| {
        closing_line
            .trim()
            .chars()
            .all(|ch| matches!(ch, '}' | ')' | ']'))
    });
    let moved = if is_like_block_indent_style {
        let mut moved = None;
        for has_raw_strings in [false, true] {
            let candidate = trim_left(snippet, indent, context.config, has_raw_strings)
                .macro_error(MacroErrorKind::Unknown, span)?;
            if same_macro_tokens(snippet, &candidate, &Config::default()) {
                moved = Some(candidate);
                break;
            }
        }
        moved
    } else {
        None
    };
    let mut kept = moved.unwrap_or_else(|| {
        let first = snippet.lines().next().unwrap_or_default();
        let is_clean = has_parsed && first.trim_end() == first;
        let from = context
            .snippet_provider
            .line_of_byte_pos(span.lo())
            .plus(usize::from(is_clean));
        let to = context.snippet_provider.line_of_byte_pos(span.hi());
        if from <= to {
            context.skipped_range.borrow_mut().push((from, to));
        }
        snippet.to_owned()
    });
    if position == MacroPosition::Item && !kept.ends_with('}') {
        kept.push(';');
    }
    Ok(kept)
}

pub(crate) fn rewrite_macro(
    mac: &ast::MacCall,
    context: &RewriteContext<'_>,
    shape: Shape,
    position: MacroPosition,
) -> RewriteResult {
    let should_skip = context
        .skip_context
        .macros
        .skip(context.snippet(mac.path.span));
    if should_skip {
        Err(RewriteError::SkipFormatting)
    } else {
        let guard = context.enter_macro();
        let result = bug::guard_part(|| {
            rewrite_macro_inner(mac, context, shape, position, guard.is_nested())
        });
        match result {
            None => {
                context.macro_rewrite_failure.replace(true);
                Err(RewriteError::MacroFailure {
                    kind: MacroErrorKind::Unknown,
                    span: mac.span(),
                })
            }
            Some(Err(e)) => {
                context.macro_rewrite_failure.replace(true);
                Err(e)
            }
            Some(Ok(rewritten)) if !keeps_exact_tokens(mac, context, &rewritten) => {
                keep_macro(context, shape.indent, position, mac.span(), true)
            }
            Some(Ok(rewritten))
                if context.snippet(mac.path.span) != "vec"
                    && !(context.config.use_try_shorthand() && convert_try_mac(mac).is_some())
                    && !same_macro_tokens(
                        context.snippet(mac.span()),
                        &rewritten,
                        context.config,
                    ) =>
            {
                keep_macro(context, shape.indent, position, mac.span(), true)
            }
            Some(rw) => rw,
        }
    }
}

fn keeps_exact_tokens(mac: &ast::MacCall, context: &RewriteContext<'_>, rewritten: &str) -> bool {
    let path = context.snippet(mac.path.span);
    let name = path.rsplit("::").next().unwrap_or(path).trim();
    if !reads_tokens(name) {
        return true;
    }
    let written = context.snippet(mac.span());
    if shows_their_text(name) {
        return same_exact_tokens(name, written, rewritten);
    }
    let [written, rewritten] = [written, rewritten].map(|call| same_floats(call, context.config));
    same_exact_tokens(name, &written, &rewritten)
}

#[expect(
    clippy::too_many_lines,
    reason = "the port keeps the functions of the original"
)]
fn rewrite_macro_inner(
    mac: &ast::MacCall,
    context: &RewriteContext<'_>,
    shape: Shape,
    position: MacroPosition,
    is_nested_macro: bool,
) -> RewriteResult {
    if context.config.use_try_shorthand()
        && let Some(expr) = convert_try_mac(mac)
    {
        context.leave_macro();
        return expr.rewrite_result(context, shape);
    }

    let original_style = macro_style(mac, context);

    let macro_name = rewrite_macro_name(context, &mac.path);
    let is_forced_bracket = FORCED_BRACKET_MACROS.contains(&macro_name.as_str());

    let style = if is_forced_bracket && !is_nested_macro {
        Delimiter::Bracket
    } else {
        original_style
    };

    let ts = mac.args.tokens.clone();
    let has_comment = contains_comment(context.snippet(mac.span()));
    if ts.is_empty() && !has_comment {
        return match style {
            Delimiter::Parenthesis if position == MacroPosition::Item => {
                Ok(format!("{macro_name}();"))
            }
            Delimiter::Bracket if position == MacroPosition::Item => Ok(format!("{macro_name}[];")),
            Delimiter::Parenthesis => Ok(format!("{macro_name}()")),
            Delimiter::Bracket => Ok(format!("{macro_name}[]")),
            Delimiter::Brace => Ok(format!("{macro_name} {{}}")),
        };
    }
    if (macro_name == "lazy_static!"
        || (context.config.style_edition() >= StyleEdition::Edition2027
            && macro_name == "lazy_static::lazy_static!"))
        && !has_comment
    {
        match format_lazy_static(context, shape, ts.clone(), mac.span(), &macro_name) {
            Ok(rw) => return Ok(rw),
            Err(RewriteError::MacroFailure {
                kind: MacroErrorKind::ParseFailure,
                ..
            }) => {}
            Err(err) => return Err(err),
        }
    }

    if context.config.channel() == Channel::Nightly && macro_name.ends_with("cfg_select!") {
        match format_cfg_select(context, shape, mac.span(), &macro_name, style, ts.clone()) {
            Ok(rw) => return Ok(rw),
            Err(RewriteError::MacroFailure {
                kind: MacroErrorKind::ParseFailure,
                ..
            }) => {}
            Err(err) => return Err(err),
        }
    }

    let Some(ParsedMacroArgs {
        args: arg_vec,
        vec_with_semi,
        trailing_comma,
    }) = parse_macro_args(ts, style, is_forced_bracket)
    else {
        return return_macro_parse_failure_fallback(context, shape.indent, position, mac.span());
    };

    if !arg_vec.is_empty() && arg_vec.iter().all(MacroArg::is_item) {
        return rewrite_macro_with_items(
            context,
            &arg_vec,
            &macro_name,
            shape,
            style,
            original_style,
            position,
            mac.span(),
        );
    }

    match style {
        Delimiter::Parenthesis => {
            if vec_with_semi {
                handle_vec_semi(context, shape, &arg_vec, &macro_name, style, mac.span())
            } else {
                overflow::rewrite_with_parens(
                    context,
                    &macro_name,
                    arg_vec.iter(),
                    shape,
                    mac.span(),
                    context.config.fn_call_width(),
                    if trailing_comma {
                        Some(SeparatorTactic::Always)
                    } else {
                        Some(SeparatorTactic::Never)
                    },
                )
                .map(|rw| match position {
                    MacroPosition::Item => format!("{rw};"),
                    _ => rw,
                })
            }
        }
        Delimiter::Bracket => {
            if vec_with_semi {
                handle_vec_semi(context, shape, &arg_vec, &macro_name, style, mac.span())
            } else {
                let mut force_trailing_comma = if trailing_comma {
                    Some(SeparatorTactic::Always)
                } else {
                    Some(SeparatorTactic::Never)
                };
                if is_forced_bracket && !is_nested_macro {
                    context.leave_macro();
                    if context.use_block_indent() {
                        force_trailing_comma = Some(SeparatorTactic::Vertical);
                    }
                }
                let rewrite = rewrite_array(
                    &macro_name,
                    arg_vec.iter(),
                    mac.span(),
                    context,
                    shape,
                    force_trailing_comma,
                    Some(original_style),
                )?;
                let comma = match position {
                    MacroPosition::Item => ";",
                    _ => "",
                };

                Ok(format!("{rewrite}{comma}"))
            }
        }
        Delimiter::Brace => {
            let snippet = context.snippet(mac.span()).trim_start_matches(|c| c != '{');
            match trim_left_preserve_layout(snippet, shape.indent, context.config) {
                Some(macro_body) => Ok(format!("{macro_name} {macro_body}")),
                None => Ok(format!("{macro_name} {snippet}")),
            }
        }
    }
}

fn handle_vec_semi(
    context: &RewriteContext<'_>,
    shape: Shape,
    arg_vec: &[MacroArg],
    macro_name: &str,
    delim_token: Delimiter,
    span: Span,
) -> RewriteResult {
    let (left, right) = match delim_token {
        Delimiter::Parenthesis => ("(", ")"),
        Delimiter::Bracket => ("[", "]"),
        Delimiter::Brace => {
            bug::report();
            ("{", "}")
        }
    };

    let mac_shape = shape.offset_left(macro_name.len(), span)?;
    let total_overhead = 8;
    let nested_shape = mac_shape.block_indent(context.config.tab_spaces());
    let [lhs, rhs, ..] = arg_vec else {
        bug::report();
        return Err(RewriteError::Unknown);
    };
    let lhs = lhs.rewrite_result(context, nested_shape)?;
    let rhs = rhs.rewrite_result(context, nested_shape)?;
    if !lhs.contains('\n')
        && !rhs.contains('\n')
        && lhs.len().plus(rhs.len()).plus(total_overhead) <= shape.width
    {
        Ok(format!("{macro_name}{left}{lhs}; {rhs}{right}"))
    } else {
        Ok(format!(
            "{}{}{}{};{}{}{}{}",
            macro_name,
            left,
            nested_shape.indent.to_string_with_newline(context.config),
            lhs,
            nested_shape.indent.to_string_with_newline(context.config),
            rhs,
            shape.indent.to_string_with_newline(context.config),
            right
        ))
    }
}

fn rewrite_empty_macro_def_body(
    context: &RewriteContext<'_>,
    span: Span,
    shape: Shape,
) -> RewriteResult {
    let block = ast::Block {
        stmts: vec![].into(),
        rules: ast::BlockCheckMode::Default,
        span,
    };
    block.rewrite_result(context, shape)
}

fn kept_macro_def(context: &RewriteContext<'_>, indent: Indent, span: Span) -> String {
    let written = context.snippet(span);
    let mut kept = remove_trailing_white_spaces(written, false);
    if kept != written && changed_token(written, &kept, context.config).is_some() {
        kept = remove_trailing_white_spaces(written, true);
    }
    if context.config.in_macro_body()
        && let Some(moved) = trim_left_preserve_layout(&kept, indent, context.config)
    {
        kept = moved;
    }
    kept
}

pub(crate) fn rewrite_macro_def(
    context: &RewriteContext<'_>,
    shape: Shape,
    indent: Indent,
    def: &ast::MacroDef,
    name: Ident,
    vis: &ast::Visibility,
    span: Span,
) -> String {
    let written = context.snippet(span);
    format_macro_def(context, shape, indent, def, name, vis, span)
        .filter(|formatted| changed_token(written, formatted, context.config).is_none())
        .unwrap_or_else(|| kept_macro_def(context, indent, span))
}

fn format_macro_def(
    context: &RewriteContext<'_>,
    shape: Shape,
    indent: Indent,
    def: &ast::MacroDef,
    name: Ident,
    vis: &ast::Visibility,
    span: Span,
) -> Option<String> {
    if context.snippet(span).ends_with(';') {
        return None;
    }

    let ts = def.body.tokens.clone();
    let mut parser = MacroParser::new(ts.iter());
    let parsed_def = parser.parse()?;

    let mut header = if def.macro_rules {
        let pos = context.snippet_provider.span_after(span, "!");
        vec![HeaderPart::new("macro_rules!", span.with_hi(pos))]
    } else {
        let macro_lo = context.snippet_provider.span_before(span, "macro");
        let macro_hi = macro_lo + BytePos(5);
        vec![
            HeaderPart::visibility(context, vis),
            HeaderPart::new("macro", mk_sp(macro_lo, macro_hi)),
        ]
    };

    header.push(HeaderPart::ident(context, name));

    let mut result = format_header(context, shape, header);

    let multi_branch_style = def.macro_rules || parsed_def.branches.len() != 1;

    let arm_shape = if multi_branch_style {
        shape
            .block_indent(context.config.tab_spaces())
            .with_max_width(context.config)
    } else {
        shape
    };

    if parsed_def.branches.is_empty() {
        let lo = context.snippet_provider.span_before(span, "{");
        result += " ";
        result += &rewrite_empty_macro_def_body(context, span.with_lo(lo), shape).ok()?;
        return Some(result);
    }

    let branch_items = itemize_list(
        context.snippet_provider,
        parsed_def.branches.iter(),
        "}",
        ";",
        |branch| branch.span.lo(),
        |branch| branch.span.hi(),
        |branch| match branch.rewrite(context, arm_shape, multi_branch_style) {
            Ok(v) => Ok(v),
            Err(_) if context.macro_rewrite_failure.get() => {
                Ok(context.snippet(branch.body).trim().to_string())
            }
            Err(e) => Err(e),
        },
        context.snippet_provider.span_after(span, "{"),
        span.hi(),
        false,
    )
    .collect::<Vec<_>>();

    let fmt = ListFormatting::new(arm_shape, context.config)
        .separator(if def.macro_rules { ";" } else { "" })
        .trailing_separator(SeparatorTactic::Always)
        .preserve_newline(true);

    if multi_branch_style {
        result += " {";
        result.push_str(&arm_shape.indent.to_string_with_newline(context.config));
    }

    result += &write_list(&branch_items, &fmt).ok()?;

    if multi_branch_style {
        result.push_str(&indent.to_string_with_newline(context.config));
        result += "}";
    }

    Some(result)
}

fn register_metavariable(
    map: &mut HashMap<String, String>,
    result: &mut String,
    name: &str,
    dollar_count: usize,
) {
    let mut new_name = "$".repeat(dollar_count.minus(1));
    let mut old_name = "$".repeat(dollar_count);

    new_name.push('z');
    new_name.push_str(name);
    old_name.push_str(name);

    result.push_str(&new_name);
    map.insert(old_name, new_name);
}

fn replace_names(input: &str) -> Option<(String, HashMap<String, String>)> {
    let mut result = String::with_capacity(input.len().plus(64));
    let mut substs = HashMap::new();
    let mut dollar_count = 0;
    let mut cur_name = String::new();

    for (kind, c) in CharClasses::new(input.chars()) {
        if kind != FullCodeCharKind::Normal {
            result.push(c);
        } else if c == '$' {
            dollar_count = dollar_count.plus(1);
        } else if dollar_count == 0 {
            result.push(c);
        } else if !c.is_alphanumeric() && !cur_name.is_empty() {
            register_metavariable(&mut substs, &mut result, &cur_name, dollar_count);

            result.push(c);
            dollar_count = 0;
            cur_name.clear();
        } else if c == '(' && cur_name.is_empty() {
            return None;
        } else if c.is_alphanumeric() || c == '_' {
            cur_name.push(c);
        }
    }

    if !cur_name.is_empty() {
        register_metavariable(&mut substs, &mut result, &cur_name, dollar_count);
    }

    Some((result, substs))
}

#[derive(Debug, Clone)]
enum MacroArgKind {
    MetaVariable(Symbol, String),
    Repeat(
        Delimiter,
        Vec<ParsedMacroArg>,
        Option<Box<ParsedMacroArg>>,
        Token,
    ),
    Delimited(Delimiter, Vec<ParsedMacroArg>),
    Separator(String, String),
    Other(String, String),
}

fn delim_token_to_str(
    context: &RewriteContext<'_>,
    delim_token: Delimiter,
    shape: Shape,
    use_multiple_lines: bool,
    inner_is_empty: bool,
) -> (String, String) {
    let (lhs, rhs) = match delim_token {
        Delimiter::Parenthesis => ("(", ")"),
        Delimiter::Bracket => ("[", "]"),
        Delimiter::Brace => {
            if inner_is_empty || use_multiple_lines {
                ("{", "}")
            } else {
                ("{ ", " }")
            }
        }
    };
    if use_multiple_lines {
        let indent_str = shape.indent.to_string_with_newline(context.config);
        let nested_indent_str = shape
            .indent
            .block_indent(context.config)
            .to_string_with_newline(context.config);
        (
            format!("{lhs}{nested_indent_str}"),
            format!("{indent_str}{rhs}"),
        )
    } else {
        (lhs.to_owned(), rhs.to_owned())
    }
}

impl MacroArgKind {
    fn starts_with_brace(&self) -> bool {
        matches!(
            *self,
            MacroArgKind::Repeat(Delimiter::Brace, _, _, _)
                | MacroArgKind::Delimited(Delimiter::Brace, _)
        )
    }

    fn starts_with_dollar(&self) -> bool {
        matches!(
            *self,
            MacroArgKind::Repeat(..) | MacroArgKind::MetaVariable(..)
        )
    }

    fn ends_with_space(&self) -> bool {
        matches!(*self, MacroArgKind::Separator(..))
    }

    fn has_meta_var(&self) -> bool {
        match *self {
            MacroArgKind::MetaVariable(..) => true,
            MacroArgKind::Repeat(_, ref args, _, _) => args.iter().any(|a| a.kind.has_meta_var()),
            _ => false,
        }
    }

    fn rewrite(
        &self,
        context: &RewriteContext<'_>,
        shape: Shape,
        use_multiple_lines: bool,
    ) -> RewriteResult {
        type DelimitedArgsRewrite = Result<(String, String, String), RewriteError>;
        let rewrite_delimited_inner = |delim_tok, args| -> DelimitedArgsRewrite {
            let inner = wrap_macro_args(context, args, shape)?;
            let (lhs, rhs) = delim_token_to_str(context, delim_tok, shape, false, inner.is_empty());
            if lhs.len().plus(inner.len()).plus(rhs.len()) <= shape.width {
                return Ok((lhs, inner, rhs));
            }

            let (lhs, rhs) = delim_token_to_str(context, delim_tok, shape, true, false);
            let nested_shape = shape
                .block_indent(context.config.tab_spaces())
                .with_max_width(context.config);
            let inner = wrap_macro_args(context, args, nested_shape)?;
            Ok((lhs, inner, rhs))
        };

        match *self {
            MacroArgKind::MetaVariable(ty, ref name) => Ok(format!("${name}:{ty}")),
            MacroArgKind::Repeat(delim_tok, ref args, ref another, ref tok) => {
                let (lhs, inner, rhs) = rewrite_delimited_inner(delim_tok, args)?;
                let another = another
                    .as_ref()
                    .and_then(|a| a.rewrite(context, shape, use_multiple_lines).ok())
                    .unwrap_or_else(String::new);
                let repeat_tok = pretty::token_to_string(tok);

                Ok(format!("${lhs}{inner}{rhs}{another}{repeat_tok}"))
            }
            MacroArgKind::Delimited(delim_tok, ref args) => {
                rewrite_delimited_inner(delim_tok, args)
                    .map(|(lhs, inner, rhs)| format!("{lhs}{inner}{rhs}"))
            }
            MacroArgKind::Separator(ref sep, ref prefix) => Ok(format!("{prefix}{sep} ")),
            MacroArgKind::Other(ref inner, ref prefix) => Ok(format!("{prefix}{inner}")),
        }
    }
}

#[derive(Debug, Clone)]
struct ParsedMacroArg {
    kind: MacroArgKind,
}

impl ParsedMacroArg {
    fn rewrite(
        &self,
        context: &RewriteContext<'_>,
        shape: Shape,
        use_multiple_lines: bool,
    ) -> RewriteResult {
        self.kind.rewrite(context, shape, use_multiple_lines)
    }
}

struct MacroArgParser {
    buf: String,
    start_tok: Token,
    is_meta_var: bool,
    last_tok: Token,
    result: Vec<ParsedMacroArg>,
}

fn last_tok(tt: &TokenTree) -> Token {
    match *tt {
        TokenTree::Token(ref t, _) => *t,
        TokenTree::Delimited(delim_span, _, delim, _) => Token {
            kind: delim.as_open_token_kind(),
            span: delim_span.close,
        },
    }
}

impl MacroArgParser {
    fn new() -> MacroArgParser {
        MacroArgParser {
            buf: String::new(),
            is_meta_var: false,
            last_tok: Token {
                kind: TokenKind::Eof,
                span: DUMMY_SP,
            },
            start_tok: Token {
                kind: TokenKind::Eof,
                span: DUMMY_SP,
            },
            result: vec![],
        }
    }

    fn set_last_tok(&mut self, tok: &TokenTree) {
        self.last_tok = last_tok(tok);
    }

    fn add_separator(&mut self) {
        let prefix = if self.need_space_prefix() {
            " ".to_owned()
        } else {
            String::new()
        };
        self.result.push(ParsedMacroArg {
            kind: MacroArgKind::Separator(self.buf.clone(), prefix),
        });
        self.buf.clear();
    }

    fn add_other(&mut self) {
        let prefix = if self.need_space_prefix() {
            " ".to_owned()
        } else {
            String::new()
        };
        self.result.push(ParsedMacroArg {
            kind: MacroArgKind::Other(self.buf.clone(), prefix),
        });
        self.buf.clear();
    }

    fn add_meta_variable(&mut self, iter: &mut TokenStreamIter<'_>) -> Option<()> {
        match iter.next() {
            Some(&TokenTree::Token(
                Token {
                    kind: TokenKind::Ident(name, _),
                    ..
                },
                _,
            )) => {
                self.result.push(ParsedMacroArg {
                    kind: MacroArgKind::MetaVariable(name, self.buf.clone()),
                });

                self.buf.clear();
                self.is_meta_var = false;
                Some(())
            }
            _ => None,
        }
    }

    fn add_delimited(&mut self, inner: Vec<ParsedMacroArg>, delim: Delimiter) {
        self.result.push(ParsedMacroArg {
            kind: MacroArgKind::Delimited(delim, inner),
        });
    }

    fn add_repeat(
        &mut self,
        inner: Vec<ParsedMacroArg>,
        delim: Delimiter,
        iter: &mut TokenStreamIter<'_>,
    ) -> Option<()> {
        let mut buffer = String::new();
        let mut first = true;

        for tok in iter {
            self.set_last_tok(tok);
            if first {
                first = false;
            }

            match tok {
                TokenTree::Token(
                    Token {
                        kind: TokenKind::Plus,
                        ..
                    }
                    | Token {
                        kind: TokenKind::Question,
                        ..
                    }
                    | Token {
                        kind: TokenKind::Star,
                        ..
                    },
                    _,
                ) => {
                    break;
                }
                TokenTree::Token(t, _) => {
                    buffer.push_str(&pretty::token_to_string(t));
                }
                TokenTree::Delimited(..) => return None,
            }
        }

        let another = if buffer.trim().is_empty() {
            None
        } else {
            Some(Box::new(ParsedMacroArg {
                kind: MacroArgKind::Other(buffer, String::new()),
            }))
        };

        self.result.push(ParsedMacroArg {
            kind: MacroArgKind::Repeat(delim, inner, another, self.last_tok),
        });
        Some(())
    }

    fn update_buffer(&mut self, t: Token) {
        if self.buf.is_empty() {
            self.start_tok = t;
        } else {
            let needs_space = match next_space(&self.last_tok.kind) {
                SpaceState::Ident => ident_like(&t),
                SpaceState::Punctuation => !ident_like(&t),
                SpaceState::Always => true,
                SpaceState::Never => false,
            };
            if force_space_before(&t.kind) || needs_space {
                self.buf.push(' ');
            }
        }

        self.buf.push_str(&pretty::token_to_string(&t));
    }

    fn need_space_prefix(&self) -> bool {
        let Some(last_arg) = self.result.last() else {
            return false;
        };
        if let MacroArgKind::MetaVariable(..) = last_arg.kind {
            if ident_like(&self.start_tok) {
                return true;
            }
            if self.start_tok.kind == TokenKind::Colon {
                return true;
            }
        }

        force_space_before(&self.start_tok.kind)
    }

    fn parse(mut self, tokens: &TokenStream) -> Option<Vec<ParsedMacroArg>> {
        let mut iter = tokens.iter();

        while let Some(tok) = iter.next() {
            match tok {
                &TokenTree::Token(
                    Token {
                        kind: TokenKind::Dollar,
                        span,
                    },
                    _,
                ) => {
                    if !self.buf.is_empty() {
                        self.add_separator();
                    }

                    self.is_meta_var = true;
                    self.start_tok = Token {
                        kind: TokenKind::Dollar,
                        span,
                    };
                }
                TokenTree::Token(
                    Token {
                        kind: TokenKind::Colon,
                        ..
                    },
                    _,
                ) if self.is_meta_var => {
                    self.add_meta_variable(&mut iter)?;
                }
                &TokenTree::Token(t, _) => self.update_buffer(t),
                &TokenTree::Delimited(_dspan, _spacing, delimited, ref tts) => {
                    if !self.buf.is_empty() {
                        if next_space(&self.last_tok.kind) == SpaceState::Always {
                            self.add_separator();
                        } else {
                            self.add_other();
                        }
                    }

                    let parser = MacroArgParser::new();
                    let delimited_arg = parser.parse(tts)?;

                    if self.is_meta_var {
                        self.add_repeat(delimited_arg, delimited, &mut iter)?;
                        self.is_meta_var = false;
                    } else {
                        self.add_delimited(delimited_arg, delimited);
                    }
                }
            }

            self.set_last_tok(tok);
        }

        if !self.buf.is_empty() {
            self.add_other();
        }

        Some(self.result)
    }
}

fn wrap_macro_args(
    context: &RewriteContext<'_>,
    args: &[ParsedMacroArg],
    shape: Shape,
) -> RewriteResult {
    wrap_macro_args_inner(context, args, shape, false)
        .or_else(|_| wrap_macro_args_inner(context, args, shape, true))
}

fn wrap_macro_args_inner(
    context: &RewriteContext<'_>,
    args: &[ParsedMacroArg],
    shape: Shape,
    use_multiple_lines: bool,
) -> RewriteResult {
    let mut result = String::with_capacity(128);
    let mut iter = args.iter().peekable();
    let indent_str = shape.indent.to_string_with_newline(context.config);

    while let Some(arg) = iter.next() {
        result.push_str(&arg.rewrite(context, shape, use_multiple_lines)?);

        if use_multiple_lines
            && (arg.kind.ends_with_space() || iter.peek().is_some_and(|a| a.kind.has_meta_var()))
        {
            if arg.kind.ends_with_space() {
                result.pop();
            }
            result.push_str(&indent_str);
        } else if let Some(next_arg) = iter.peek() {
            let space_before_dollar =
                !arg.kind.ends_with_space() && next_arg.kind.starts_with_dollar();
            let space_before_brace = next_arg.kind.starts_with_brace();
            if space_before_dollar || space_before_brace {
                result.push(' ');
            }
        }
    }

    if !use_multiple_lines && result.len() >= shape.width {
        Err(RewriteError::Unknown)
    } else {
        Ok(result)
    }
}

fn format_macro_args(
    context: &RewriteContext<'_>,
    token_stream: &TokenStream,
    shape: Shape,
) -> RewriteResult {
    let span = span_for_token_stream(token_stream);
    if !context.config.format_macro_matchers() {
        return Ok(match span {
            Some(span) => context.snippet(span).to_owned(),
            None => String::new(),
        });
    }
    let span = span.unwrap_or_else(|| {
        bug::report();
        DUMMY_SP
    });
    let parsed_args = MacroArgParser::new()
        .parse(token_stream)
        .macro_error(MacroErrorKind::ParseFailure, span)?;
    let written = context.snippet(span);
    let formatted = wrap_macro_args(context, &parsed_args, shape)?;
    Ok(if same_exact_tokens("", written, &formatted) {
        formatted
    } else {
        written.to_owned()
    })
}

fn span_for_token_stream(token_stream: &TokenStream) -> Option<Span> {
    token_stream.iter().next().map(TokenTree::span)
}

#[derive(Copy, Clone, PartialEq)]
enum SpaceState {
    Never,
    Punctuation,
    Ident,
    Always,
}

fn force_space_before(tok: &TokenKind) -> bool {
    matches!(
        tok,
        TokenKind::Eq
            | TokenKind::Lt
            | TokenKind::Le
            | TokenKind::EqEq
            | TokenKind::Ne
            | TokenKind::Ge
            | TokenKind::Gt
            | TokenKind::AndAnd
            | TokenKind::OrOr
            | TokenKind::Bang
            | TokenKind::Tilde
            | TokenKind::PlusEq
            | TokenKind::MinusEq
            | TokenKind::StarEq
            | TokenKind::SlashEq
            | TokenKind::PercentEq
            | TokenKind::CaretEq
            | TokenKind::AndEq
            | TokenKind::OrEq
            | TokenKind::ShlEq
            | TokenKind::ShrEq
            | TokenKind::At
            | TokenKind::RArrow
            | TokenKind::LArrow
            | TokenKind::FatArrow
            | TokenKind::Plus
            | TokenKind::Minus
            | TokenKind::Star
            | TokenKind::Slash
            | TokenKind::Percent
            | TokenKind::Caret
            | TokenKind::And
            | TokenKind::Or
            | TokenKind::Shl
            | TokenKind::Shr
            | TokenKind::Pound
            | TokenKind::Dollar
    )
}

fn ident_like(tok: &Token) -> bool {
    matches!(
        tok.kind,
        TokenKind::Ident(..) | TokenKind::Literal(..) | TokenKind::Lifetime(..)
    )
}

fn next_space(tok: &TokenKind) -> SpaceState {
    match tok {
        TokenKind::Bang
        | TokenKind::And
        | TokenKind::Tilde
        | TokenKind::At
        | TokenKind::Comma
        | TokenKind::Dot
        | TokenKind::DotDot
        | TokenKind::DotDotDot
        | TokenKind::DotDotEq
        | TokenKind::Question => SpaceState::Punctuation,

        TokenKind::PathSep
        | TokenKind::Pound
        | TokenKind::Dollar
        | TokenKind::OpenParen
        | TokenKind::CloseParen
        | TokenKind::OpenBrace
        | TokenKind::CloseBrace
        | TokenKind::OpenBracket
        | TokenKind::CloseBracket => SpaceState::Never,

        TokenKind::Literal(..) | TokenKind::Ident(..) | TokenKind::Lifetime(..) => {
            SpaceState::Ident
        }

        _ => SpaceState::Always,
    }
}

pub(crate) fn convert_try_mac(mac: &ast::MacCall) -> Option<ast::Expr> {
    let path = pretty::path_to_string(&mac.path);
    if path == "try" || path == "r#try" {
        let ts = mac.args.tokens.clone();

        Some(ast::Expr {
            kind: ast::ExprKind::Try(parse_expr(ts)?),
            span: mac.span(),
            attrs: ast::AttrVec::new(),
        })
    } else {
        None
    }
}

pub(crate) fn macro_style(mac: &ast::MacCall, context: &RewriteContext<'_>) -> Delimiter {
    let snippet = context.snippet(mac.span());
    let paren_pos = snippet.find_uncommented("(").unwrap_or(usize::MAX);
    let bracket_pos = snippet.find_uncommented("[").unwrap_or(usize::MAX);
    let brace_pos = snippet.find_uncommented("{").unwrap_or(usize::MAX);

    if paren_pos < bracket_pos && paren_pos < brace_pos {
        Delimiter::Parenthesis
    } else if bracket_pos < brace_pos {
        Delimiter::Bracket
    } else {
        Delimiter::Brace
    }
}

struct MacroParser<'a> {
    iter: TokenStreamIter<'a>,
}

impl<'a> MacroParser<'a> {
    const fn new(iter: TokenStreamIter<'a>) -> Self {
        Self { iter }
    }

    fn parse(&mut self) -> Option<Macro> {
        let mut branches = vec![];
        while self.iter.peek().is_some() {
            branches.push(self.parse_branch()?);
        }

        Some(Macro { branches })
    }

    fn parse_branch(&mut self) -> Option<MacroBranch> {
        let tok = self.iter.next()?;
        let (lo, args_paren_kind) = match tok {
            TokenTree::Token(..) => return None,
            &TokenTree::Delimited(delimited_span, _, d, _) => (delimited_span.open.lo(), d),
        };
        let args = TokenStream::new(vec![tok.clone()]);
        match self.iter.next()? {
            TokenTree::Token(
                Token {
                    kind: TokenKind::FatArrow,
                    ..
                },
                _,
            ) => {}
            _ => return None,
        }
        let (mut hi, body, whole_body) = match self.iter.next()? {
            TokenTree::Token(..) => return None,
            TokenTree::Delimited(delimited_span, ..) => {
                let entire = delimited_span.entire();
                (
                    entire.hi(),
                    Span::new(entire.lo() + BytePos(1), entire.hi() - BytePos(1)),
                    entire,
                )
            }
        };
        if let Some(TokenTree::Token(
            Token {
                kind: TokenKind::Semi,
                span,
            },
            _,
        )) = self.iter.peek()
        {
            hi = span.hi();
            self.iter.next();
        }
        Some(MacroBranch {
            span: mk_sp(lo, hi),
            args_paren_kind,
            args,
            body,
            whole_body,
        })
    }
}

struct Macro {
    branches: Vec<MacroBranch>,
}

struct MacroBranch {
    span: Span,
    args_paren_kind: Delimiter,
    args: TokenStream,
    body: Span,
    whole_body: Span,
}

impl MacroBranch {
    fn rewrite(
        &self,
        context: &RewriteContext<'_>,
        shape: Shape,
        multi_branch_style: bool,
    ) -> RewriteResult {
        if self.args_paren_kind != Delimiter::Parenthesis {
            return Err(RewriteError::MacroFailure {
                kind: MacroErrorKind::Unknown,
                span: self.span,
            });
        }

        let old_body = context.snippet(self.body).trim();
        let has_block_body = old_body.starts_with('{');
        let mut prefix_width = 5;
        if context.config.style_edition() >= StyleEdition::Edition2024 && has_block_body {
            prefix_width = 6;
        }
        let mut result = format_macro_args(
            context,
            &self.args,
            shape.sub_width(prefix_width, self.span)?,
        )?;

        if multi_branch_style {
            result += " =>";
        }

        if !context.config.format_macro_bodies() {
            result += " ";
            result += context.snippet(self.whole_body);
            return Ok(result);
        }

        let (body_str, substs) =
            replace_names(old_body).macro_error(MacroErrorKind::ReplaceMacroVariable, self.span)?;

        let mut config = context.config.clone();

        result += " {";

        let body_indent = if has_block_body {
            shape.indent
        } else {
            shape.indent.block_indent(&config)
        };
        let new_width = config.max_width().wrapping_sub(body_indent.width());
        config.set_max_width(new_width);

        let new_body_snippet =
            if let Some(new_body) = crate::formatting::format_snippet(&body_str, &config, true) {
                new_body
            } else {
                let new_width = new_width.wrapping_add(config.tab_spaces());
                config.set_max_width(new_width);
                match crate::formatting::format_code_block(&body_str, &config, true) {
                    Some(new_body) => new_body,
                    None => {
                        return Err(RewriteError::MacroFailure {
                            kind: MacroErrorKind::Unknown,
                            span: self.span,
                        });
                    }
                }
            };

        if !filtered_str_fits(
            &new_body_snippet.snippet,
            config.max_width(),
            context.config.tab_spaces(),
            shape,
        ) {
            return Err(RewriteError::ExceedsMaxWidth {
                configured_width: shape.width,
                span: self.span,
            });
        }

        let indent_str = body_indent.to_string(&config);
        let mut new_body = LineClasses::new(new_body_snippet.snippet.trim_end())
            .enumerate()
            .fold(
                (String::new(), true),
                |(mut s, need_indent), (i, (kind, ref l))| {
                    if !is_empty_line(l)
                        && need_indent
                        && !new_body_snippet.is_line_non_formatted(i.plus(1))
                    {
                        s.push_str(&indent_str);
                    }
                    (s + l + "\n", indent_next_line(kind, l, &config))
                },
            )
            .0;

        for (old, new) in &substs {
            if old_body.contains(new) {
                return Err(RewriteError::MacroFailure {
                    kind: MacroErrorKind::ReplaceMacroVariable,
                    span: self.span,
                });
            }
            new_body = new_body.replace(new, old);
        }

        if has_block_body {
            result += new_body.trim();
        } else if !new_body.is_empty() {
            result += "\n";
            result += &new_body;
            result.push_str(&shape.indent.to_string(&config));
        }

        result += "}";

        Ok(result)
    }
}

fn format_lazy_static(
    context: &RewriteContext<'_>,
    shape: Shape,
    ts: TokenStream,
    span: Span,
    macro_name: &str,
) -> RewriteResult {
    let mut result = String::with_capacity(1024);
    let nested_shape = shape
        .block_indent(context.config.tab_spaces())
        .with_max_width(context.config);

    result.push_str(macro_name);
    result.push_str(" {");
    result.push_str(&nested_shape.indent.to_string_with_newline(context.config));

    let parsed_elems = parse_lazy_static(ts)
        .ok()
        .macro_error(MacroErrorKind::ParseFailure, span)?;
    let last = parsed_elems.len().minus(1);
    for (i, (vis, id, ty, expr)) in parsed_elems.iter().enumerate() {
        let vis = crate::utils::format_visibility(context, vis);
        let mut stmt = String::with_capacity(128);
        stmt.push_str(&vis);
        stmt.push_str("static ref ");
        stmt.push_str(&id.to_string());
        stmt.push_str(": ");
        stmt.push_str(&ty.rewrite_result(context, nested_shape)?);
        stmt.push_str(" =");
        result.push_str(&rewrite_assign_rhs(
            context,
            stmt,
            expr,
            &RhsAssignKind::Expr,
            nested_shape.sub_width(1, expr.span)?,
        )?);
        result.push(';');
        if i != last {
            result.push_str(&nested_shape.indent.to_string_with_newline(context.config));
        }
    }

    result.push_str(&shape.indent.to_string_with_newline(context.config));
    result.push('}');

    Ok(result)
}

fn rewrite_macro_with_items(
    context: &RewriteContext<'_>,
    items: &[MacroArg],
    macro_name: &str,
    shape: Shape,
    style: Delimiter,
    original_style: Delimiter,
    position: MacroPosition,
    span: Span,
) -> RewriteResult {
    let style_to_delims = |style| match style {
        Delimiter::Parenthesis => ("(", ")"),
        Delimiter::Bracket => ("[", "]"),
        Delimiter::Brace => (" {", "}"),
    };

    let (opener, closer) = style_to_delims(style);
    let (original_opener, _) = style_to_delims(original_style);
    let trailing_semicolon = match style {
        Delimiter::Parenthesis | Delimiter::Bracket if position == MacroPosition::Item => ";",
        _ => "",
    };

    let mut visitor = FmtVisitor::from_context(context);
    visitor.block_indent = shape.indent.block_indent(context.config);

    visitor.last_pos = context
        .snippet_provider
        .span_after(span, original_opener.trim());
    for item in items {
        let MacroArg::Item(item) = item else {
            return Err(RewriteError::Unknown);
        };
        visitor.visit_item(item);
    }

    let mut result = String::with_capacity(256);
    result.push_str(macro_name);
    result.push_str(opener);
    result.push_str(&visitor.block_indent.to_string_with_newline(context.config));
    result.push_str(visitor.buffer.trim());
    result.push_str(&shape.indent.to_string_with_newline(context.config));
    result.push_str(closer);
    result.push_str(trailing_semicolon);
    Ok(result)
}

fn format_cfg_select(
    context: &RewriteContext<'_>,
    shape: Shape,
    span: Span,
    name: &str,
    delim_token: Delimiter,
    ts: TokenStream,
) -> RewriteResult {
    let mut rewrite = String::with_capacity((span.hi() - span.lo()).to_usize().times(2));
    rewrite.push_str(name);

    let (opening_delim, closing_delim) = match delim_token {
        Delimiter::Brace => ("{", "}"),
        Delimiter::Bracket => ("[", "]"),
        Delimiter::Parenthesis => ("(", ")"),
    };

    if matches!(delim_token, Delimiter::Brace) {
        rewrite.push(' ');
    }

    let arms = parse_cfg_select_arms(ts)
        .ok()
        .macro_error(MacroErrorKind::ParseFailure, span)?;

    if arms.is_empty() {
        let lo = context.snippet_provider.span_after(span, opening_delim);
        let hi = context.snippet_provider.span_before(span, closing_delim);

        crate::items::format_empty_struct_or_tuple(
            context,
            mk_sp(lo, hi),
            shape.indent,
            &mut rewrite,
            opening_delim,
            closing_delim,
        );
        return Ok(rewrite);
    }
    rewrite.push_str(opening_delim);

    let nested_shape = shape.block_indent(context.config.tab_spaces());
    rewrite.push_str(&nested_shape.indent.to_string_with_newline(context.config));

    let last_arm = arms.last();

    context.leave_macro();

    let items = itemize_list(
        context.snippet_provider,
        arms.iter(),
        closing_delim,
        "}",
        |arm| arm.span().lo(),
        |arm| arm.span().hi(),
        |arm| {
            let predicate_str = match &arm.predicate {
                CfgSelectFormatPredicate::Wildcard(_t) => Cow::Borrowed("_"),
                CfgSelectFormatPredicate::Cfg(meta_item_inner) => {
                    Cow::Owned(meta_item_inner.rewrite_result(context, nested_shape)?)
                }
            };

            crate::matches::rewrite_match_body(
                context,
                &arm.expr,
                &predicate_str,
                nested_shape,
                false,
                arm.arrow.span,
                last_arm.is_some_and(|last| last.span() == arm.span()),
            )
        },
        context.snippet_provider.span_after(span, opening_delim),
        span.hi(),
        false,
    );
    let arms_vec: Vec<_> = items.collect();

    let fmt = ListFormatting::new(nested_shape, context.config)
        .separator("")
        .align_comments(false)
        .preserve_newline(true);

    rewrite.push_str(&write_list(&arms_vec, &fmt)?);
    rewrite.push('\n');
    rewrite.push_str(&shape.indent.to_string(context.config));
    rewrite.push_str(closing_delim);

    Ok(rewrite)
}
