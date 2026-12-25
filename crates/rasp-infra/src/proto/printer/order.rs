/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use super::super::keyword::Keyword;
use super::super::token::Tokens;
use super::super::tree::{Decl, DefKind, Expr, Import, Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in super::super) enum Rank {
    Syntax,
    Package,
    Import,
    Option,
    Body,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Key<'a> {
    rank: Rank,
    last: bool,
    text: &'a str,
    name: String,
}

pub(super) struct Placed<'f> {
    pub(super) source: usize,
    pub(super) decl: &'f Decl,
}

pub(in super::super) fn rank(decl: &Decl) -> Rank {
    match decl {
        Decl::Syntax(_) => Rank::Syntax,
        Decl::Package(_) => Rank::Package,
        Decl::Import(_) => Rank::Import,
        Decl::Def(def) if def.kind == DefKind::Option => Rank::Option,
        _ => Rank::Body,
    }
}

fn import_key<'a>(tokens: &Tokens<'a>, import: &Import) -> (bool, &'a str) {
    let optional = import
        .modifiers
        .iter()
        .any(|modifier| tokens.is(*modifier, Keyword::Option));
    let text = match import.path {
        Some(Expr::Literal(token)) => tokens.text(token),
        _ => "",
    };
    (optional, text)
}

fn is_extension(tokens: &Tokens<'_>, path: Path) -> bool {
    path.components(tokens)
        .next()
        .is_some_and(|first| first.extension(tokens).is_some())
}

fn is_canonical(tokens: &Tokens<'_>, path: Path) -> bool {
    let mut previous = None;
    for component in path.components(tokens) {
        let Some(name) = component.name else {
            return false;
        };
        let name = tokens.span(name);
        let separator = component.separator.map(|token| tokens.span(token));
        let start = separator.map_or(name.start, |separator| separator.start);
        if separator.is_some_and(|separator| separator.end != name.start)
            || previous.is_some_and(|end| separator.is_none() || end != start)
        {
            return false;
        }
        if let Some(inner) = component.extension(tokens) {
            let span = inner.span(tokens);
            if name.start + 1 != span.start
                || name.end != span.end + 1
                || !is_canonical(tokens, inner)
            {
                return false;
            }
        }
        previous = Some(name.end);
    }
    true
}

fn sort_name(tokens: &Tokens<'_>, path: Path) -> String {
    if is_canonical(tokens, path) {
        return tokens.slice(path.span(tokens)).to_owned();
    }
    path.components(tokens)
        .filter(|component| component.name.is_some())
        .flat_map(|component| {
            let ident = component.ident(tokens);
            component.separator.into_iter().chain(ident)
        })
        .map(|token| tokens.text(token))
        .collect()
}

fn key<'a>(tokens: &Tokens<'a>, decl: &Decl) -> Key<'a> {
    let rank = rank(decl);
    let mut key = Key {
        rank,
        last: false,
        text: "",
        name: String::new(),
    };
    match decl {
        Decl::Import(import) => (key.last, key.text) = import_key(tokens, import),
        Decl::Def(def) if rank == Rank::Option => {
            if let Some(name) = def.name {
                key.last = is_extension(tokens, name);
                key.name = sort_name(tokens, name);
            }
        }
        _ => {}
    }
    key
}

pub(super) fn sorted<'f>(tokens: &Tokens<'_>, decls: &'f [Decl]) -> Vec<Placed<'f>> {
    let mut placed = in_source_order(decls);
    placed.sort_by_cached_key(|placed| key(tokens, placed.decl));
    placed
}

pub(super) fn in_source_order(decls: &[Decl]) -> Vec<Placed<'_>> {
    decls
        .iter()
        .enumerate()
        .map(|(source, decl)| Placed { source, decl })
        .collect()
}
