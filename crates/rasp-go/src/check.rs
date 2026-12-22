use std::borrow::Cow;
use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::mem;

use crate::ast::{Decl, Expr, File, Spec, Stmt};
use crate::constraint;
use crate::literal::unquote;
use crate::scanner::Scanner;
use crate::source::Pos;
use crate::token::Token;
use crate::walk::{Visitor, walk_file};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Trace(Vec<u8>);

impl Hasher for Trace {
    fn finish(&self) -> u64 {
        self.0.len() as u64
    }

    fn write(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    fn write_u8(&mut self, byte: u8) {
        self.0.push(byte);
    }

    fn write_isize(&mut self, discriminant: isize) {
        match u8::try_from(discriminant) {
            Ok(byte) => self.0.push(byte),
            Err(_) => self.write(&discriminant.to_le_bytes()),
        }
    }
}

#[derive(Default)]
struct Shape(Trace);

impl<'a, 's> Visitor<'a, 's> for Shape {
    fn expr(&mut self, expr: &'a Expr<'s>) -> bool {
        match expr {
            Expr::Paren(_) => return true,
            Expr::Chan(chan) => chan.dir.hash(&mut self.0),
            Expr::Unary(unary) => unary.op.hash(&mut self.0),
            Expr::Binary(binary) => binary.op.hash(&mut self.0),
            _ => {}
        }
        mem::discriminant(expr).hash(&mut self.0);
        true
    }

    fn leave_expr(&mut self, expr: &'a Expr<'s>) {
        if !matches!(expr, Expr::Paren(_)) {
            0_u8.hash(&mut self.0);
        }
    }

    fn stmt(&mut self, stmt: &'a Stmt<'s>) -> bool {
        match stmt {
            Stmt::Empty { .. } => return false,
            Stmt::Expr(_) => {}
            Stmt::Switch(_) | Stmt::TypeSwitch(_) => Token::Switch.hash(&mut self.0),
            _ => mem::discriminant(stmt).hash(&mut self.0),
        }
        true
    }

    fn leave_stmt(&mut self, stmt: &'a Stmt<'s>) {
        if !matches!(stmt, Stmt::Expr(_)) {
            1_u8.hash(&mut self.0);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Fingerprint {
    code: Trace,
    comments: u64,
}

const fn mixed(letter: u32) -> u64 {
    let mixed = (letter as u64 ^ 0x9E37_79B9).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed ^ (mixed >> 31)
}

const ASCII_LETTERS: [u64; 128] = {
    let mut table = [0; 128];
    let mut byte = 0;
    while byte < 128 {
        if (byte as u8).is_ascii_alphanumeric() {
            table[byte] = mixed(byte as u32);
        }
        byte += 1;
    }
    table
};

fn letters(text: &str) -> u64 {
    if text.is_ascii() {
        return text
            .bytes()
            .map(|byte| ASCII_LETTERS[usize::from(byte & 0x7F)])
            .fold(0, u64::wrapping_add);
    }
    text.chars()
        .filter(|letter| letter.is_alphanumeric())
        .map(|letter| mixed(u32::from(letter)))
        .fold(0, u64::wrapping_add)
}

fn comment_letters(file: &File<'_>) -> u64 {
    file.comments
        .iter()
        .flat_map(|group| group.list.iter())
        .filter(|comment| {
            !constraint::is_plus_build(comment.text) && !constraint::is_go_build(comment.text)
        })
        .map(|comment| letters(comment.text))
        .fold(0, u64::wrapping_add)
}

pub(crate) fn fingerprint(file: &File<'_>) -> Fingerprint {
    let mut shape = Shape::default();
    let imports: BTreeSet<(&str, Option<Cow<'_, [u8]>>)> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Gen(decl) if decl.tok == Token::Import => Some(decl.specs.iter()),
            _ => None,
        })
        .flatten()
        .filter_map(|spec| match spec {
            Spec::Import(spec) => Some((spec.local_name(), unquote(spec.path.value))),
            _ => None,
        })
        .collect();
    if let Expr::Ident(name) = &file.name {
        name.name.hash(&mut shape.0);
    }
    imports.hash(&mut shape.0);
    walk_file(&mut shape, file);
    Fingerprint {
        code: shape.0,
        comments: comment_letters(file),
    }
}

pub(crate) fn body_start(file: &File<'_>) -> Pos {
    file.decls
        .iter()
        .find(|decl| !matches!(decl, Decl::Gen(decl) if decl.tok == Token::Import))
        .map_or(Pos(u32::MAX), Decl::pos)
}

struct Tokens<'s> {
    scanner: Scanner<'s>,
    start: Pos,
    comma: bool,
    held: Option<(Token, Cow<'s, str>)>,
}

impl<'s> Tokens<'s> {
    fn new(source: &'s str, start: Pos) -> Option<Self> {
        Some(Self {
            scanner: Scanner::new(source).ok()?,
            start,
            comma: false,
            held: None,
        })
    }

    fn next(&mut self) -> Option<(Token, Cow<'s, str>)> {
        if let Some(held) = self.held.take() {
            return Some(held);
        }
        loop {
            let kind = self.scanner.scan().ok()?;
            if kind != Token::Eof && self.scanner.pos() < self.start {
                continue;
            }
            let text = match kind {
                Token::Comment | Token::Semicolon | Token::LParen => continue,
                Token::RParen => {
                    self.comma = false;
                    continue;
                }
                Token::Comma => {
                    self.comma = true;
                    continue;
                }
                Token::Int | Token::Float | Token::Imag => {
                    let text = self.scanner.source_text();
                    if text.as_bytes()[0] == b'0' || text.bytes().any(|c| c.is_ascii_uppercase()) {
                        let lower = text.to_ascii_lowercase();
                        Cow::Owned(lower.trim_start_matches(['0', '_']).to_owned())
                    } else {
                        Cow::Borrowed(text)
                    }
                }
                _ if kind.is_literal() => self.scanner.text(kind),
                _ => Cow::Borrowed(""),
            };
            let token = (kind, text);
            let closes = matches!(kind, Token::RBrack | Token::RBrace);
            if mem::take(&mut self.comma) && !closes {
                self.held = Some(token);
                return Some((Token::Comma, Cow::Borrowed("")));
            }
            return Some(token);
        }
    }
}

pub(crate) fn same_tokens(before: (&str, Pos), after: (&str, Pos), simplified: bool) -> bool {
    let streams = (
        Tokens::new(before.0, before.1),
        Tokens::new(after.0, after.1),
    );
    let (Some(mut before), Some(mut after)) = streams else {
        return false;
    };
    while let Some(new) = after.next() {
        loop {
            let Some(old) = before.next() else {
                return false;
            };
            if old == new {
                break;
            }
            if !simplified || old.0 == Token::Eof {
                return false;
            }
        }
        if new.0 == Token::Eof {
            return true;
        }
    }
    false
}
