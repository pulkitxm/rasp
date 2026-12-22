use super::super::keyword::Keyword;
use super::super::token::{TokenId, Tokens};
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

fn sort_name(tokens: &Tokens<'_>, path: Path) -> String {
    let inner = path.start.0..=tokens.ends(path.end).1.0;
    if !inner.map(TokenId).any(|id| tokens.kind(id).is_trivia()) {
        return tokens.slice(path.span(tokens)).to_owned();
    }
    let mut name = String::new();
    for component in path.components(tokens) {
        let ident = component.ident(tokens);
        for token in component.separator.into_iter().chain(ident) {
            name.push_str(tokens.text(token));
        }
    }
    name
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
