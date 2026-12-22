/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::cmp::Ordering;

use super::keyword::Keyword;
use super::printer::{Rank, rank};
use super::token::{Span, TokenId, TokenKind, Tokens};
use super::tree::{CompactOptions, Decl, Diagnostic, Dict, Expr, FieldExpr, File, Item};

const BYTE_ORDER_MARK: &str = "\u{feff}";
const BLANKS: [char; 3] = [' ', '\t', '\r'];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Code,
    Dropped,
    Field,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Piece<'a> {
    text: &'a str,
    starts_field: bool,
}

struct Word<'a> {
    token: TokenId,
    piece: Piece<'a>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Remark {
    lines: Vec<String>,
}

struct Part<'a> {
    rank: Rank,
    words: Vec<Word<'a>>,
}

struct Meaning<'a> {
    parts: Vec<Part<'a>>,
    remarks: Vec<(Remark, TokenId)>,
}

struct Roles<'t, 'a> {
    tokens: &'t Tokens<'a>,
    roles: Vec<Role>,
}

pub(super) fn find_unsafe(file: &File<'_>) -> Option<Diagnostic> {
    let tokens = &file.tokens;
    let unknown = tokens.ids().find(|id| {
        tokens.kind(*id) == TokenKind::Unrecognized
            && (id.0 > 0 || tokens.text(*id) != BYTE_ORDER_MARK)
    });
    if let Some(id) = unknown {
        return Some(Diagnostic {
            span: tokens.leaf_span(id),
            message: "unrecognized character".to_owned(),
        });
    }
    let lone = |decl: &Decl| matches!(decl, Decl::Body(_)).then(|| decl.span(tokens));
    file.decls.iter().find_map(lone).map(|span| Diagnostic {
        span,
        message: "a block without a declaration".to_owned(),
    })
}

impl Roles<'_, '_> {
    fn set(&mut self, token: Option<TokenId>, role: Role) {
        if let Some(slot) = token.and_then(|token| self.roles.get_mut(token.0)) {
            *slot = role;
        }
    }

    fn trailing_comma<T>(&mut self, items: &[Item<T>]) {
        self.set(items.last().and_then(|item| item.delimiter), Role::Dropped);
    }

    fn decls(&mut self, decls: &[Decl]) {
        for decl in decls {
            self.options(decl.options());
            match decl {
                Decl::Empty(token) => self.set(Some(*token), Role::Dropped),
                Decl::Syntax(decl) => self.expr(decl.value.as_ref()),
                Decl::Import(decl) => self.expr(decl.path.as_ref()),
                Decl::Range(decl) => {
                    self.trailing_comma(&decl.ranges);
                    for item in &decl.ranges {
                        self.expr(Some(&item.value));
                    }
                }
                Decl::Package(_) => {}
                Decl::Body(body) => self.decls(&body.decls),
                Decl::Def(def) => {
                    self.expr(def.value.as_ref());
                    if let Some(body) = &def.body {
                        self.decls(&body.decls);
                    }
                }
            }
        }
    }

    fn options(&mut self, options: Option<&CompactOptions>) {
        let Some(options) = options else { return };
        self.trailing_comma(&options.entries);
        for item in &options.entries {
            self.expr(Some(&item.value.value));
        }
    }

    fn expr(&mut self, expr: Option<&Expr>) {
        match expr {
            None | Some(Expr::Literal(_) | Expr::Path(_)) => {}
            Some(Expr::Prefixed(prefixed)) => self.expr(prefixed.expr.as_ref()),
            Some(Expr::Range(range)) => {
                self.expr(Some(&range.start));
                self.expr(range.end.as_ref());
            }
            Some(Expr::Array(array)) => {
                self.trailing_comma(&array.elements);
                for item in &array.elements {
                    self.expr(Some(&item.value));
                }
            }
            Some(Expr::Dict(dict)) => self.dict(dict),
            Some(Expr::Field(field)) => self.field(field),
        }
    }

    fn dict(&mut self, dict: &Dict) {
        for item in &dict.fields {
            let first = item.value.span(self.tokens).map(|span| span.start);
            let first = first.and_then(|start| self.tokens.starting_at(start));
            self.set(first, Role::Field);
            self.set(item.delimiter, Role::Dropped);
            self.field(&item.value);
        }
    }

    fn field(&mut self, field: &FieldExpr) {
        self.expr(field.key.as_ref());
        self.expr(field.value.as_ref());
        if field.key.is_some() && field.value.is_some() {
            self.set(field.colon, Role::Dropped);
        }
    }
}

impl Remark {
    fn new(text: &str) -> Self {
        let lines = if let Some(line) = text.strip_prefix("//") {
            vec![line.replace("*/", "* /").trim_matches(BLANKS).to_owned()]
        } else {
            let text = text.strip_prefix("/*").unwrap_or(text);
            text.strip_suffix("*/")
                .unwrap_or(text)
                .split('\n')
                .map(|line| line.trim_matches(BLANKS).to_owned())
                .collect()
        };
        Self { lines }
    }
}

fn word<'a>(tokens: &Tokens<'a>, token: TokenId, role: Role) -> Option<Word<'a>> {
    if role == Role::Dropped || tokens.kind(token).is_trivia() {
        return None;
    }
    let text = tokens.text(token);
    let text = match text {
        "<" if tokens.is(token, Keyword::Angles) => "{",
        ">" if tokens.is(token, Keyword::Angles) => "}",
        _ => text,
    };
    Some(Word {
        token,
        piece: Piece {
            text,
            starts_field: role == Role::Field,
        },
    })
}

impl<'a> Part<'a> {
    fn name(&self) -> impl Iterator<Item = &Piece<'a>> {
        let pieces = self.words.iter().map(|word| &word.piece);
        pieces.take_while(|piece| piece.text != "=")
    }

    fn order(&self, other: &Self) -> Ordering {
        self.rank.cmp(&other.rank).then_with(|| match self.rank {
            Rank::Import | Rank::Option => self.name().cmp(other.name()),
            Rank::Syntax | Rank::Package | Rank::Body => Ordering::Equal,
        })
    }
}

impl<'a> Meaning<'a> {
    fn of(file: &File<'a>) -> Self {
        let tokens = &file.tokens;
        let mut roles = Roles {
            tokens,
            roles: vec![Role::Code; tokens.len()],
        };
        roles.decls(&file.decls);
        let roles = roles.roles;
        let mut starts: Vec<_> = file
            .decls
            .iter()
            .filter_map(|decl| {
                let start = tokens.starting_at(decl.span(tokens).start)?;
                Some((rank(decl), start.0))
            })
            .collect();
        match starts.first_mut() {
            Some(first) => first.1 = 0,
            None => starts.push((Rank::Body, 0)),
        }
        let ends = starts.iter().skip(1).map(|(_, start)| *start);
        let mut parts: Vec<_> = starts
            .iter()
            .zip(ends.chain([tokens.len()]))
            .map(|((rank, start), end)| Part {
                rank: *rank,
                words: (*start..end)
                    .filter_map(|index| word(tokens, TokenId(index), *roles.get(index)?))
                    .collect(),
            })
            .collect();
        parts.sort_by(Part::order);
        let mut remarks: Vec<_> = tokens
            .ids()
            .filter(|id| tokens.kind(*id) == TokenKind::Comment)
            .map(|id| (Remark::new(tokens.text(id)), id))
            .collect();
        remarks.sort();
        Self { parts, remarks }
    }

    fn words(&self) -> impl Iterator<Item = (&Piece<'a>, TokenId)> {
        self.parts
            .iter()
            .flat_map(|part| part.words.iter().map(|word| (&word.piece, word.token)))
    }

    fn remarks(&self) -> impl Iterator<Item = (&Remark, TokenId)> {
        self.remarks.iter().map(|(remark, token)| (remark, *token))
    }
}

fn first_change<'a, T: PartialEq + 'a>(
    before: impl Iterator<Item = (&'a T, TokenId)>,
    mut after: impl Iterator<Item = (&'a T, TokenId)>,
) -> Result<(), Option<TokenId>> {
    for (item, token) in before {
        if after.next().is_none_or(|(other, _)| other != item) {
            return Err(Some(token));
        }
    }
    if after.next().is_some() {
        Err(None)
    } else {
        Ok(())
    }
}

pub(super) fn compare(file: &File<'_>, printed: &File<'_>) -> Result<(), Diagnostic> {
    let (before, after) = (Meaning::of(file), Meaning::of(printed));
    let refusal = |token: Option<TokenId>, what: &str| Diagnostic {
        span: token.map_or(Span::at(0), |token| file.tokens.leaf_span(token)),
        message: format!("formatting would change {what} here"),
    };
    first_change(before.words(), after.words()).map_err(|token| refusal(token, "code"))?;
    first_change(before.remarks(), after.remarks()).map_err(|token| refusal(token, "a comment"))
}
