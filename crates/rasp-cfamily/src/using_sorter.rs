/*! Sorting of consecutive using declarations, ported from
`clang/lib/Format/UsingDeclarationsSorter.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use std::cell::OnceCell;
use std::cmp::Ordering;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::analyzer::{Analyzer, Context, KeptLines};
use crate::budget::is_spent;
use crate::kinds::{Kind, LangOpts, TT};
use crate::line::Line;
use crate::raw_lexer::RawLexer;
use crate::replacements::{Replacement, Replacements};
use crate::style::{FormatStyle, SortUsingDeclarationsOptions};
use crate::token::{Tok, TokenSet};

const MOST_DEPENDENCIES: usize = 10_000;

fn compare_insensitive(left: &str, right: &str) -> Ordering {
    left.bytes()
        .map(|byte| byte.to_ascii_lowercase())
        .cmp(right.bytes().map(|byte| byte.to_ascii_lowercase()))
}

fn split_names(label: &str) -> impl Iterator<Item = &str> {
    label.split("::").filter(|name| !name.is_empty())
}

fn compare_labels_lexicographic_numeric(left: &str, right: &str) -> Ordering {
    let mut left_names = split_names(left).peekable();
    let mut right_names = split_names(right).peekable();
    while let (Some(left_name), Some(right_name)) = (left_names.next(), right_names.next()) {
        let left_is_last = left_names.peek().is_none();
        let right_is_last = right_names.peek().is_none();
        if left_is_last {
            if !right_is_last {
                return Ordering::Less;
            }
            return compare_insensitive(left_name, right_name);
        }
        if right_is_last {
            return Ordering::Greater;
        }
        let order = compare_insensitive(left_name, right_name);
        if order != Ordering::Equal {
            return order;
        }
    }
    Ordering::Equal
}

fn compare_labels_lexicographic(left: &str, right: &str) -> Ordering {
    let mut left_names = split_names(left);
    let mut right_names = split_names(right);
    loop {
        match (left_names.next(), right_names.next()) {
            (Some(left_name), Some(right_name)) => {
                let order = compare_insensitive(left_name, right_name);
                if order != Ordering::Equal {
                    return order;
                }
            }
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (None, None) => return Ordering::Equal,
        }
    }
}

fn compare_labels(left: &str, right: &str, options: SortUsingDeclarationsOptions) -> Ordering {
    if options == SortUsingDeclarationsOptions::LexicographicNumeric {
        compare_labels_lexicographic_numeric(left, right)
    } else {
        compare_labels_lexicographic(left, right)
    }
}

#[derive(Clone)]
struct UsingDeclaration<'a> {
    line: Line<'a>,
    label: String,
    in_class: bool,
}

fn using_declaration_label(using_tok: Tok<'_>) -> Option<String> {
    let mut label = String::new();
    let mut tok = using_tok.nxt();
    if let Some(current) = tok
        && current.is(Kind::KwTypename)
    {
        label.push_str("typename ");
        tok = current.nxt();
    }
    if let Some(current) = tok
        && current.is(Kind::Coloncolon)
    {
        label.push_str("::");
        tok = current.nxt();
    }
    let mut has_identifier = false;
    while let Some(current) = tok
        && current.is(Kind::Identifier)
    {
        has_identifier = true;
        label.push_str(current.text.get());
        tok = current.nxt();
        let Some(coloncolon) = tok.filter(|tok| tok.is(Kind::Coloncolon)) else {
            break;
        };
        label.push_str("::");
        tok = coloncolon.nxt();
    }
    (has_identifier
        && tok.is_some_and(|tok| tok.is((Kind::Semi, Kind::Comma)))
        && !label.is_empty())
    .then_some(label)
}

pub struct UsedName<'t> {
    pub scopes: Vec<&'t str>,
    pub introduced: Option<&'t str>,
}

pub fn used_names<'t>(
    declaration: impl Iterator<Item = &'t str>,
    in_class: bool,
) -> Vec<UsedName<'t>> {
    let mut names = Vec::new();
    let mut parts: Vec<&str> = Vec::new();
    for code in declaration.chain(std::iter::once(";")) {
        match code {
            "using" | "typename" | "::" => {}
            "," | ";" => {
                let mut scopes = std::mem::take(&mut parts);
                if let Some(last) = scopes.pop() {
                    let is_a_constructor = in_class && scopes.last() == Some(&last);
                    names.push(UsedName {
                        scopes,
                        introduced: (!is_a_constructor).then_some(last),
                    });
                }
            }
            _ => parts.push(code),
        }
    }
    names
}

fn defined_names(code: &str, lang: LangOpts) -> FxHashSet<&str> {
    let mut lexer = RawLexer::new(code, lang);
    let mut names = FxHashSet::default();
    let mut before = Kind::Unknown;
    loop {
        let token = lexer.lex();
        let text = || code.get(token.start as usize..(token.start + token.len) as usize);
        if token.kind == Kind::Eof || is_spent() {
            return names;
        }
        if before == Kind::Hash && text() == Some("define") {
            let name = lexer.lex();
            names.extend(code.get(name.start as usize..(name.start + name.len) as usize));
        }
        before = token.kind;
    }
}

fn loses_text(
    declarations: &[UsingDeclaration<'_>],
    sorted: &[UsingDeclaration<'_>],
    code: &str,
) -> bool {
    let text = |declaration: &UsingDeclaration<'_>| {
        let line = declaration.line;
        code.get(line.first.loc.get() as usize..line.last().end_loc() as usize)
    };
    let is_shared = declarations
        .iter()
        .skip(1)
        .any(|declaration| declaration.line.first.newlines_before.get() == 0);
    if is_shared
        && declarations
            .iter()
            .any(|declaration| declaration.line.last().is(TT::LineComment))
    {
        return true;
    }
    if sorted.len() == declarations.len() {
        return false;
    }
    let kept: FxHashMap<&str, _> = sorted
        .iter()
        .map(|declaration| (declaration.label.as_str(), text(declaration)))
        .collect();
    declarations
        .iter()
        .any(|declaration| kept.get(declaration.label.as_str()) != Some(&text(declaration)))
}

fn breaks_a_dependency(
    declarations: &[UsingDeclaration<'_>],
    sorted: &[UsingDeclaration<'_>],
    defined: &FxHashSet<&str>,
) -> bool {
    let places: FxHashMap<&str, usize> = sorted
        .iter()
        .enumerate()
        .map(|(place, declaration)| (declaration.label.as_str(), place))
        .collect();
    let place = |declaration: &UsingDeclaration<'_>| places.get(declaration.label.as_str());
    let names: Vec<_> = declarations
        .iter()
        .map(|declaration| {
            let tokens = std::iter::successors(Some(declaration.line.first), |tok| tok.nxt());
            let codes = tokens
                .filter(|tok| tok.is_not(Kind::Comment))
                .map(|tok| tok.text.get());
            used_names(codes, declaration.in_class)
        })
        .collect();
    let is_defined = |name: &str| defined.contains(name);
    if !defined.is_empty()
        && names.iter().flatten().any(|name| {
            name.scopes.iter().any(|scope| is_defined(scope))
                || name.introduced.is_some_and(is_defined)
        })
    {
        return true;
    }
    let mut users: FxHashMap<&str, Vec<(usize, &UsingDeclaration<'_>)>> = FxHashMap::default();
    for (at, (declaration, names)) in declarations.iter().zip(&names).enumerate() {
        for scope in names.iter().flat_map(|name| &name.scopes) {
            users.entry(scope).or_default().push((at, declaration));
        }
    }
    let mut pairs = 0;
    for (at, (declaration, names)) in declarations.iter().zip(&names).enumerate() {
        for user in names.iter().filter_map(|name| users.get(name.introduced?)) {
            pairs += user.len();
            if pairs > MOST_DEPENDENCIES
                || user.iter().any(|&(other_at, other)| {
                    other.label != declaration.label
                        && at.cmp(&other_at) != place(declaration).cmp(&place(other))
                })
            {
                return true;
            }
        }
    }
    false
}

fn end_block<'a>(
    declarations: &mut Vec<UsingDeclaration<'_>>,
    code: &'a str,
    defined: &OnceCell<FxHashSet<&'a str>>,
    fixes: &mut Replacements,
    style: &FormatStyle,
) {
    if !declarations
        .iter()
        .any(|declaration| declaration.line.affected.get())
    {
        declarations.clear();
        return;
    }
    let options = style.sort_using_declarations;
    let mut sorted = declarations.clone();
    sorted.sort_by(|left, right| compare_labels(&left.label, &right.label, options));
    sorted.dedup_by(|current, kept| current.label == kept.label);
    let is_sorted = declarations.len() == sorted.len()
        && declarations
            .iter()
            .zip(&sorted)
            .all(|(old, new)| std::ptr::eq(old.line, new.line));
    if is_sorted {
        declarations.clear();
        return;
    }
    let defined = defined.get_or_init(|| defined_names(code, LangOpts::new(style)));
    if loses_text(declarations, &sorted, code)
        || breaks_a_dependency(declarations, &sorted, defined)
    {
        declarations.clear();
        return;
    }
    for (index, declaration) in declarations.iter().enumerate() {
        let line = declaration.line;
        let end = line.last().end_loc();
        let Some(replacing) = sorted.get(index) else {
            let _ = fixes.add(Replacement::range(line.first.ws_start.get(), end, ""));
            continue;
        };
        if std::ptr::eq(line, replacing.line) {
            continue;
        }
        let sorted_begin = replacing.line.first.loc.get() as usize;
        let sorted_end = replacing.line.last().end_loc() as usize;
        let Some(text) = code.get(sorted_begin..sorted_end) else {
            continue;
        };
        let _ = fixes.add(Replacement::range(line.first.loc.get(), end, text));
    }
    declarations.clear();
}

#[derive(Default)]
pub struct UsingDeclarationsSorter;

impl Analyzer for UsingDeclarationsSorter {
    fn kept_lines(&self) -> KeptLines {
        KeptLines::All
    }

    fn analyze<'a>(
        &mut self,
        context: &Context<'a, '_>,
        style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        let fixes = sort_using_declarations(context.env.code, style, lines, &TokenSet::default());
        (fixes, 0)
    }
}

pub fn sort_using_declarations(
    code: &str,
    style: &FormatStyle,
    lines: &[Line<'_>],
    laid_out: &TokenSet,
) -> Replacements {
    let mut fixes = Replacements::default();
    let mut declarations: Vec<UsingDeclaration<'_>> = Vec::new();
    let defined = OnceCell::new();
    let mut classes: Vec<bool> = Vec::new();
    for &line in lines {
        let first = line.first;
        if !line.in_pp_directive.get() {
            for tok in std::iter::successors(Some(first), |tok| tok.nxt()) {
                if tok.is(Kind::LBrace) {
                    classes.push(tok.is((TT::ClassLBrace, TT::StructLBrace, TT::UnionLBrace)));
                } else if tok.is(Kind::RBrace) {
                    classes.pop();
                }
            }
        }
        if line.in_pp_directive.get()
            || !line.starts_with((Kind::KwUsing,))
            || laid_out.keeps(first)
        {
            end_block(&mut declarations, code, &defined, &mut fixes, style);
            continue;
        }
        let is_in_another_body = declarations
            .last()
            .is_some_and(|last| last.line.level.get() != line.level.get());
        if first.newlines_before.get() > 1 || is_in_another_body {
            end_block(&mut declarations, code, &defined, &mut fixes, style);
        }
        let using_tok = if first.is(Kind::Comment) {
            first.next_non_comment()
        } else {
            Some(first)
        };
        let Some(label) = using_tok.and_then(using_declaration_label) else {
            end_block(&mut declarations, code, &defined, &mut fixes, style);
            continue;
        };
        declarations.push(UsingDeclaration {
            line,
            label,
            in_class: classes.last().copied().unwrap_or_default(),
        });
    }
    end_block(&mut declarations, code, &defined, &mut fixes, style);
    fixes
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::{compare_labels_lexicographic, compare_labels_lexicographic_numeric};

    #[test]
    fn orders_labels() {
        for (left, right, lexicographic, numeric) in [
            ("a::b", "a::B", Ordering::Equal, Ordering::Equal),
            ("a::b", "a::b::c", Ordering::Less, Ordering::Less),
            ("a::z", "a::b::c", Ordering::Greater, Ordering::Less),
            ("::a::b", "a::b", Ordering::Equal, Ordering::Equal),
            ("z", "a::b", Ordering::Greater, Ordering::Less),
            ("a_b", "aB", Ordering::Less, Ordering::Less),
        ] {
            assert_eq!(compare_labels_lexicographic(left, right), lexicographic);
            assert_eq!(compare_labels_lexicographic_numeric(left, right), numeric);
            assert_eq!(
                compare_labels_lexicographic_numeric(right, left),
                numeric.reverse()
            );
        }
    }
}
