/*! Ported from `src/tools/rustfmt/src/utils.rs` of rust-lang/rust 1.100.1, and changed.
Copyright The Rust Project Contributors. MIT OR Apache-2.0, see `NOTICE`. */

use crate::count::Count;
use std::borrow::Cow;

use crate::bug::{self, Cut};
use crate::syntax::ast::YieldKind;
use crate::syntax::ast::{
    self, Attribute, ImplRestriction, MetaItem, MetaItemInner, MetaItemKind, MutRestriction, Path,
    RestrictionKind, Visibility, VisibilityKind,
};
use crate::syntax::pretty;
use crate::syntax::span::{BytePos, Ident, Span, sym};
use crate::verify::is_loop_with_value;
use unicode_width::UnicodeWidthStr;

use crate::comment::{CharClasses, FullCodeCharKind, LineClasses, filter_normal_code};
use crate::config::{Config, StyleEdition};
use crate::rewrite::RewriteContext;
use crate::shape::{Indent, Shape};

pub(crate) fn rewrite_ident<'a>(context: &'a RewriteContext<'_>, ident: Ident) -> &'a str {
    context.snippet(ident.span)
}

pub(crate) fn extra_offset(text: &str, shape: Shape) -> usize {
    match text.rfind('\n') {
        Some(idx) => text
            .len()
            .saturating_sub(idx.plus(1).plus(shape.used_width())),
        None => text.len(),
    }
}

pub(crate) fn is_same_visibility(a: &Visibility, b: &Visibility) -> bool {
    match (&a.kind, &b.kind) {
        (
            VisibilityKind::Restricted { path: p, .. },
            VisibilityKind::Restricted { path: q, .. },
        ) => pretty::path_to_string(p) == pretty::path_to_string(q),
        (VisibilityKind::Public, VisibilityKind::Public)
        | (VisibilityKind::Inherited, VisibilityKind::Inherited) => true,
        _ => false,
    }
}

pub(crate) fn format_visibility(
    context: &RewriteContext<'_>,
    vis: &Visibility,
) -> Cow<'static, str> {
    match vis.kind {
        VisibilityKind::Public => Cow::from("pub "),
        VisibilityKind::Inherited => Cow::from(""),
        VisibilityKind::Restricted { ref path, .. } => {
            let Path { ref segments, .. } = **path;
            let mut segments_iter = segments.iter().map(|seg| rewrite_ident(context, seg.ident));
            if path.is_global() && segments_iter.next().is_none() {
                bug::report();
            }
            let is_keyword = |s: &str| s == "crate" || s == "self" || s == "super";
            let path = segments_iter.collect::<Vec<_>>().join("::");
            let in_str = if is_keyword(&path) { "" } else { "in " };

            Cow::from(format!("pub({in_str}{path}) "))
        }
    }
}

pub(crate) fn format_impl_restriction(
    context: &RewriteContext<'_>,
    impl_restriction: &ImplRestriction,
) -> String {
    format_restriction("impl", context, &impl_restriction.kind)
}

pub(crate) fn format_mut_restriction(
    context: &RewriteContext<'_>,
    mut_restriction: &MutRestriction,
) -> String {
    format_restriction("mut", context, &mut_restriction.kind)
}

fn format_restriction(
    kw: &'static str,
    context: &RewriteContext<'_>,
    restriction: &RestrictionKind,
) -> String {
    match restriction {
        RestrictionKind::Unrestricted => String::new(),
        RestrictionKind::Restricted { path, shorthand } => {
            let Path { ref segments, .. } = **path;
            let mut segments_iter = segments.iter().map(|seg| rewrite_ident(context, seg.ident));
            if path.is_global() && segments_iter.next().is_none() {
                bug::report();
            }
            let path = itertools::join(segments_iter, "::");
            let in_str = if *shorthand { "" } else { "in " };

            format!("{kw}({in_str}{path}) ")
        }
    }
}

pub(crate) fn format_coro(coroutine_marker: ast::CoroutineMarker) -> &'static str {
    match coroutine_marker.kind {
        ast::CoroutineKind::Async => "async ",
        ast::CoroutineKind::Gen => "gen ",
        ast::CoroutineKind::AsyncGen => "async gen ",
    }
}

pub(crate) fn format_constness(constness: ast::Const) -> &'static str {
    match constness {
        ast::Const::Yes(..) => "const ",
        ast::Const::No => "",
    }
}

pub(crate) fn format_defaultness(defaultness: ast::Defaultness) -> &'static str {
    match defaultness {
        ast::Defaultness::Implicit => "",
        ast::Defaultness::Default(..) => "default ",
        ast::Defaultness::Final(..) => "final ",
    }
}

pub(crate) fn format_safety(unsafety: ast::Safety) -> &'static str {
    match unsafety {
        ast::Safety::Unsafe(..) => "unsafe ",
        ast::Safety::Safe(..) => "safe ",
        ast::Safety::Default => "",
    }
}

pub(crate) fn format_auto(is_auto: ast::IsAuto) -> &'static str {
    match is_auto {
        ast::IsAuto::Yes => "auto ",
        ast::IsAuto::No => "",
    }
}

pub(crate) fn format_mutability(mutability: ast::Mutability) -> &'static str {
    match mutability {
        ast::Mutability::Mut => "mut ",
        ast::Mutability::Not => "",
    }
}

pub(crate) fn format_pinned_mutability(mutability: ast::Mutability) -> &'static str {
    match mutability {
        ast::Mutability::Mut => "mut",
        ast::Mutability::Not => "const",
    }
}

pub(crate) fn format_pinnedness_and_mutability(
    pinnedness: ast::Pinnedness,
    mutability: ast::Mutability,
) -> (&'static str, &'static str) {
    match (pinnedness, mutability) {
        (ast::Pinnedness::Pinned, ast::Mutability::Mut) => ("pin ", "mut "),
        (ast::Pinnedness::Pinned, ast::Mutability::Not) => ("pin ", "const "),
        (ast::Pinnedness::Not, ast::Mutability::Mut) => ("", "mut "),
        (ast::Pinnedness::Not, ast::Mutability::Not) => ("", ""),
    }
}

pub(crate) fn format_range_end(end: ast::RangeEnd) -> &'static str {
    match end {
        ast::RangeEnd::Included(ast::RangeSyntax::DotDotDot) => "...",
        ast::RangeEnd::Included(ast::RangeSyntax::DotDotEq) => "..=",
        ast::RangeEnd::Excluded => "..",
    }
}

pub(crate) fn format_extern(ext: ast::Extern, explicit_abi: bool) -> Cow<'static, str> {
    match ext {
        ast::Extern::None => Cow::from(""),
        ast::Extern::Implicit(_) if explicit_abi => Cow::from("extern \"C\" "),
        ast::Extern::Implicit(_) => Cow::from("extern "),
        ast::Extern::Explicit(abi, _) if abi.symbol_unescaped == sym::C && !explicit_abi => {
            Cow::from("extern ")
        }
        ast::Extern::Explicit(abi, _) => {
            Cow::from(format!(r#"extern "{}" "#, abi.symbol_unescaped))
        }
    }
}

pub(crate) fn ptr_vec_to_ref_vec<T>(vec: &[Box<T>]) -> Vec<&T> {
    vec.iter().map(|x| &**x).collect::<Vec<_>>()
}

pub(crate) fn filter_attributes(
    attrs: &[ast::Attribute],
    style: ast::AttrStyle,
) -> Vec<ast::Attribute> {
    attrs
        .iter()
        .filter(|a| a.style == style)
        .cloned()
        .collect::<Vec<_>>()
}

pub(crate) fn inner_attributes(attrs: &[ast::Attribute]) -> Vec<ast::Attribute> {
    filter_attributes(attrs, ast::AttrStyle::Inner)
}

pub(crate) fn outer_attributes(attrs: &[ast::Attribute]) -> Vec<ast::Attribute> {
    filter_attributes(attrs, ast::AttrStyle::Outer)
}

pub(crate) fn is_single_line(s: &str) -> bool {
    !s.chars().any(|c| c == '\n')
}

pub(crate) fn first_line_contains_single_line_comment(s: &str) -> bool {
    s.lines().next().is_some_and(|l| l.contains("//"))
}

pub(crate) fn last_line_contains_single_line_comment(s: &str) -> bool {
    s.lines().last().is_some_and(|l| l.contains("//"))
}

pub(crate) fn is_attributes_extendable(attrs_str: &str) -> bool {
    !attrs_str.contains('\n') && !last_line_contains_single_line_comment(attrs_str)
}

pub(crate) fn first_line_width(s: &str) -> usize {
    unicode_str_width(s.split('\n').next().unwrap_or(""))
}

pub(crate) fn last_line_width(s: &str, tab_spaces: usize) -> usize {
    let last_line = s.rsplit('\n').next().unwrap_or("");
    let (prefix_width, prefix_end) = get_prefix_space_width_and_end(last_line, tab_spaces);
    prefix_width.saturating_add(unicode_str_width(last_line.cut(prefix_end..)))
}

pub(crate) fn last_line_used_width(s: &str, offset: usize, tab_spaces: usize) -> usize {
    if s.contains('\n') {
        last_line_width(s, tab_spaces)
    } else {
        offset.plus(unicode_str_width(s))
    }
}

pub(crate) fn trimmed_last_line_width(s: &str) -> usize {
    unicode_str_width(match s.rfind('\n') {
        Some(n) => s.cut((n.plus(1))..).trim(),
        None => s.trim(),
    })
}

pub(crate) fn last_line_extendable(s: &str) -> bool {
    if s.ends_with("\"#") {
        return true;
    }
    for c in s.chars().rev() {
        match c {
            '(' | ')' | ']' | '}' | '?' | '>' => {}
            '\n' => break,
            _ if c.is_whitespace() => {}
            _ => return false,
        }
    }
    true
}

fn is_skip(meta_item: &MetaItem) -> bool {
    match meta_item.kind {
        MetaItemKind::Word => {
            let path_str = pretty::path_to_string(&meta_item.path);
            path_str == "rustfmt::skip" || path_str == "rustfmt_skip"
        }
        MetaItemKind::List(ref l) => {
            meta_item.has_name(sym::cfg_attr)
                && matches!(l.as_slice(), [_, attr] if is_skip_nested(attr))
        }
        MetaItemKind::NameValue(_) => false,
    }
}

fn is_skip_nested(meta_item: &MetaItemInner) -> bool {
    match meta_item {
        MetaItemInner::MetaItem(mi) => is_skip(mi),
        MetaItemInner::Lit(_) => false,
    }
}

pub(crate) fn contains_skip(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|a| a.meta().is_some_and(|a| is_skip(&a)))
}

pub(crate) fn semicolon_for_expr(context: &RewriteContext<'_>, expr: &ast::Expr) -> bool {
    if context.is_macro_def {
        return false;
    }

    match expr.kind {
        ast::ExprKind::Ret(..) | ast::ExprKind::Continue(..) | ast::ExprKind::Break(..) => {
            context.config.trailing_semicolon()
        }
        _ => false,
    }
}

pub(crate) fn semicolon_for_stmt(
    context: &RewriteContext<'_>,
    stmt: &ast::Stmt,
    is_last_expr: bool,
) -> bool {
    match stmt.kind {
        ast::StmtKind::Semi(ref expr) => match expr.kind {
            ast::ExprKind::While(..) | ast::ExprKind::ForLoop { .. } => false,
            ast::ExprKind::Loop(..) => is_loop_with_value(context.snippet(expr.span)),
            ast::ExprKind::Break(..) | ast::ExprKind::Continue(..) | ast::ExprKind::Ret(..) => {
                context.config.trailing_semicolon() || !is_last_expr
            }
            _ => true,
        },
        ast::StmtKind::Expr(..) => false,
        _ => true,
    }
}

pub(crate) fn stmt_expr(stmt: &ast::Stmt) -> Option<&ast::Expr> {
    match stmt.kind {
        ast::StmtKind::Expr(ref expr) => Some(expr),
        _ => None,
    }
}

pub(crate) fn count_newlines(input: &str) -> usize {
    memchr::memchr_iter(b'\n', input.as_bytes()).count()
}

pub(crate) fn mk_sp(lo: BytePos, hi: BytePos) -> Span {
    Span::new(lo, hi)
}

pub(crate) fn mk_sp_lo_plus_one(lo: BytePos) -> Span {
    Span::new(lo, lo + BytePos(1))
}

pub(crate) fn wrap_str(
    s: String,
    max_width: usize,
    tab_spaces: usize,
    shape: Shape,
) -> Option<String> {
    if filtered_str_fits(&s, max_width, tab_spaces, shape) {
        Some(s)
    } else {
        None
    }
}

pub(crate) fn filtered_str_fits(
    snippet: &str,
    max_width: usize,
    tab_spaces: usize,
    shape: Shape,
) -> bool {
    let snippet = &filter_normal_code(snippet);
    if !snippet.is_empty() {
        if first_line_width(snippet) > shape.width {
            return false;
        }
        if is_single_line(snippet) {
            return true;
        }
        if snippet
            .lines()
            .skip(1)
            .any(|line| unicode_str_width(line) > max_width)
        {
            return false;
        }
        if last_line_width(snippet, tab_spaces) > shape.used_width().wrapping_add(shape.width) {
            return false;
        }
    }
    true
}

pub(crate) fn colon_spaces(config: &Config) -> &'static str {
    let before = config.space_before_colon();
    let after = config.space_after_colon();
    match (before, after) {
        (true, true) => " : ",
        (true, false) => " :",
        (false, true) => ": ",
        (false, false) => ":",
    }
}

pub(crate) fn left_most_sub_expr(e: &ast::Expr) -> &ast::Expr {
    match e.kind {
        ast::ExprKind::Call(ref e, _)
        | ast::ExprKind::Binary(_, ref e, _)
        | ast::ExprKind::Cast(ref e, _)
        | ast::ExprKind::Type(ref e, _)
        | ast::ExprKind::Assign(ref e, _, _)
        | ast::ExprKind::AssignOp(_, ref e, _)
        | ast::ExprKind::Field(ref e, _)
        | ast::ExprKind::Index(ref e, _, _)
        | ast::ExprKind::Range(Some(ref e), _, _)
        | ast::ExprKind::Try(ref e) => left_most_sub_expr(e),
        _ => e,
    }
}

pub(crate) fn starts_with_newline(s: &str) -> bool {
    s.starts_with('\n') || s.starts_with("\r\n")
}

pub(crate) fn first_line_ends_with(s: &str, c: char) -> bool {
    s.lines().next().is_some_and(|l| l.ends_with(c))
}

pub(crate) fn is_block_expr(context: &RewriteContext<'_>, expr: &ast::Expr, repr: &str) -> bool {
    match expr.kind {
        ast::ExprKind::MacCall(..)
        | ast::ExprKind::Call(..)
        | ast::ExprKind::MethodCall(..)
        | ast::ExprKind::Array(..)
        | ast::ExprKind::Struct(..)
        | ast::ExprKind::While(..)
        | ast::ExprKind::If(..)
        | ast::ExprKind::Block(..)
        | ast::ExprKind::ConstBlock(..)
        | ast::ExprKind::Gen(..)
        | ast::ExprKind::Loop(..)
        | ast::ExprKind::ForLoop { .. }
        | ast::ExprKind::TryBlock(..)
        | ast::ExprKind::Match(..) => repr.contains('\n'),
        ast::ExprKind::Paren(ref expr)
        | ast::ExprKind::Binary(_, _, ref expr)
        | ast::ExprKind::Index(_, ref expr, _)
        | ast::ExprKind::Unary(_, ref expr)
        | ast::ExprKind::Try(ref expr)
        | ast::ExprKind::Yield(YieldKind::Prefix(Some(ref expr))) => {
            is_block_expr(context, expr, repr)
        }
        ast::ExprKind::Closure(ref closure) => is_block_expr(context, &closure.body, repr),
        ast::ExprKind::Lit(_) => {
            repr.contains('\n') && trimmed_last_line_width(repr) <= context.config.tab_spaces()
        }
        ast::ExprKind::AddrOf(..)
        | ast::ExprKind::Assign(..)
        | ast::ExprKind::AssignOp(..)
        | ast::ExprKind::Await(..)
        | ast::ExprKind::Break(..)
        | ast::ExprKind::Cast(..)
        | ast::ExprKind::Continue(..)
        | ast::ExprKind::Field(..)
        | ast::ExprKind::Move(..)
        | ast::ExprKind::OffsetOf(..)
        | ast::ExprKind::UnsafeBinderCast(..)
        | ast::ExprKind::Let(..)
        | ast::ExprKind::Path(..)
        | ast::ExprKind::Range(..)
        | ast::ExprKind::Repeat(..)
        | ast::ExprKind::Ret(..)
        | ast::ExprKind::Become(..)
        | ast::ExprKind::Yeet(..)
        | ast::ExprKind::Tup(..)
        | ast::ExprKind::Use(..)
        | ast::ExprKind::Type(..)
        | ast::ExprKind::Yield(..)
        | ast::ExprKind::Underscore => false,
    }
}

pub(crate) fn remove_trailing_white_spaces(text: &str, keeps_comments: bool) -> String {
    let mut buffer = String::with_capacity(text.len());
    let mut space_buffer = String::with_capacity(128);
    for (char_kind, c) in CharClasses::new(text.chars()) {
        match c {
            '\n' => {
                if char_kind == FullCodeCharKind::InString
                    || keeps_comments && char_kind.is_comment()
                {
                    buffer.push_str(&space_buffer);
                }
                space_buffer.clear();
                buffer.push('\n');
            }
            _ if c.is_whitespace() => {
                space_buffer.push(c);
            }
            _ => {
                if !space_buffer.is_empty() {
                    buffer.push_str(&space_buffer);
                    space_buffer.clear();
                }
                buffer.push(c);
            }
        }
    }
    buffer
}

pub(crate) fn trim_left_preserve_layout(
    orig: &str,
    indent: Indent,
    config: &Config,
) -> Option<String> {
    trim_left(orig, indent, config, false)
}

pub(crate) fn trim_left(
    orig: &str,
    indent: Indent,
    config: &Config,
    has_raw_strings: bool,
) -> Option<String> {
    let continues = |line: &str| !has_raw_strings && line.ends_with('\\');
    let mut lines = LineClasses::new(orig);
    let (first_kind, first_line) = lines
        .next()
        .map(|(kind, line)| (kind, line.trim_end().to_owned()))?;
    let mut is_string_open = first_kind.is_string() && !continues(&first_line);
    let mut trimmed_lines = Vec::with_capacity(16);

    let mut veto_trim = false;
    let min_prefix_space_width = lines
        .filter_map(|(kind, line)| {
            let mut trimmed = true;
            let prefix_space_width = if is_empty_line(&line) {
                None
            } else {
                let (prefix_width, _) = get_prefix_space_width_and_end(&line, config.tab_spaces());
                Some(prefix_width)
            };

            let new_veto_trim_value = (kind == FullCodeCharKind::InString
                || (config.style_edition() >= StyleEdition::Edition2024
                    && kind == FullCodeCharKind::InStringCommented))
                && !line.ends_with('\\');
            let is_in_string = is_string_open;
            is_string_open = kind.is_string() && !continues(&line);
            let line = if is_in_string && !veto_trim && !new_veto_trim_value {
                trimmed = false;
                line.trim_end().to_owned()
            } else if veto_trim || new_veto_trim_value {
                veto_trim = new_veto_trim_value;
                trimmed = false;
                line
            } else {
                line.trim().to_owned()
            };
            trimmed_lines.push((trimmed, line, prefix_space_width));

            match kind {
                FullCodeCharKind::InStringCommented | FullCodeCharKind::EndStringCommented
                    if config.style_edition() >= StyleEdition::Edition2024 =>
                {
                    None
                }
                FullCodeCharKind::InString | FullCodeCharKind::EndString => None,
                _ => prefix_space_width,
            }
        })
        .min()?;

    Some(
        first_line
            + "\n"
            + &trimmed_lines
                .iter()
                .map(
                    |&(trimmed, ref line, prefix_space_width)| match prefix_space_width {
                        _ if !trimmed => line.to_owned(),
                        Some(original_indent_width) => {
                            let new_indent_width = indent
                                .width()
                                .plus(original_indent_width.saturating_sub(min_prefix_space_width));
                            let new_indent = Indent::from_width(config, new_indent_width);
                            format!("{}{}", new_indent.to_string(config), line)
                        }
                        None => String::new(),
                    },
                )
                .collect::<Vec<_>>()
                .join("\n"),
    )
}

pub(crate) fn indent_next_line(kind: FullCodeCharKind, line: &str, config: &Config) -> bool {
    if kind.is_string() {
        config.format_strings() && line.ends_with('\\')
    } else if config.style_edition() >= StyleEdition::Edition2024 {
        !kind.is_commented_string()
    } else {
        true
    }
}

pub(crate) fn is_empty_line(s: &str) -> bool {
    s.is_empty() || s.chars().all(char::is_whitespace)
}

fn get_prefix_space_width_and_end(s: &str, tab_spaces: usize) -> (usize, usize) {
    let mut width = 0_usize;

    for (i, c) in s.char_indices() {
        match c {
            ' ' => width = width.plus(1),
            '\t' => width = width.saturating_add(tab_spaces),
            _ => return (width, i),
        }
    }
    (width, s.len())
}

pub(crate) fn unicode_str_width(s: &str) -> usize {
    s.width()
}
