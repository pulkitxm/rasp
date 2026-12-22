use super::keyword::Keyword;
use super::printer::sorted;
use super::token::{TokenId, TokenKind, Tokens};
use super::tree::{CompactOptions, Decl, Dict, Expr, FieldExpr, File, Item};
use crate::Error;

const BYTE_ORDER_MARK: &str = "\u{feff}";
const BLANKS: [char; 3] = [' ', '\t', '\r'];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Code,
    Dropped,
    Field,
}

#[derive(Debug, PartialEq, Eq)]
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

pub(super) struct Meaning<'a> {
    words: Vec<Word<'a>>,
    remarks: Vec<(Remark, TokenId)>,
}

struct Roles<'t, 'a> {
    tokens: &'t Tokens<'a>,
    roles: Vec<Role>,
}

pub(super) fn reject_unknown(file: &File<'_>) -> Result<(), Error> {
    let tokens = &file.tokens;
    let unknown = tokens.ids().find(|id| {
        tokens.kind(*id) == TokenKind::Unrecognized
            && (id.0 > 0 || tokens.text(*id) != BYTE_ORDER_MARK)
    });
    match unknown {
        Some(id) => Err(file.error_at(tokens.leaf_span(id).start, "unrecognized character")),
        None => Ok(()),
    }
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

impl<'a> Meaning<'a> {
    pub(super) fn of(file: &File<'a>) -> Self {
        let tokens = &file.tokens;
        let mut roles = Roles {
            tokens,
            roles: vec![Role::Code; tokens.len()],
        };
        roles.decls(&file.decls);
        let roles = roles.roles;
        let mut bounds: Vec<usize> = file
            .decls
            .iter()
            .filter_map(|decl| tokens.starting_at(decl.span(tokens).start))
            .map(|id| id.0)
            .collect();
        if let Some(first) = bounds.first_mut() {
            *first = 0;
        }
        bounds.push(tokens.len());
        let words = sorted(tokens, &file.decls)
            .iter()
            .filter_map(|placed| {
                let start = *bounds.get(placed.source)?;
                Some(start..*bounds.get(placed.source + 1)?)
            })
            .flatten()
            .filter_map(|index| word(tokens, TokenId(index), *roles.get(index)?))
            .collect();
        let mut remarks: Vec<_> = tokens
            .ids()
            .filter(|id| tokens.kind(*id) == TokenKind::Comment)
            .map(|id| (Remark::new(tokens.text(id)), id))
            .collect();
        remarks.sort();
        Self { words, remarks }
    }

    pub(super) fn compare(&self, file: &File<'_>, printed: &Self) -> Result<(), Error> {
        let ours = self.words.iter().map(|word| &word.piece);
        if !ours.eq(printed.words.iter().map(|word| &word.piece)) {
            let mut theirs = printed.words.iter();
            let changed = self
                .words
                .iter()
                .find(|word| theirs.next().is_none_or(|other| other.piece != word.piece));
            return Err(changed_at(file, changed.map(|word| word.token), "code"));
        }
        let ours = self.remarks.iter().map(|(remark, _)| remark);
        if !ours.eq(printed.remarks.iter().map(|(remark, _)| remark)) {
            let mut theirs = printed.remarks.iter();
            let changed = self
                .remarks
                .iter()
                .find(|(remark, _)| theirs.next().is_none_or(|(other, _)| other != remark));
            return Err(changed_at(file, changed.map(|(_, id)| *id), "a comment"));
        }
        Ok(())
    }
}

fn changed_at(file: &File<'_>, token: Option<TokenId>, what: &str) -> Error {
    let offset = token.map_or(0, |token| file.tokens.leaf_span(token).start);
    file.error_at(offset, format!("formatting would change {what} here"))
}
