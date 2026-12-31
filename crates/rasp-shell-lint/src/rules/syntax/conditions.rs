use std::borrow::Cow;

use rasp_shell::ast::{Command, TestExpr, Word};

use crate::commands::Call;
use crate::script::Script;
use crate::tree::{Id, Node, Role, offset};
use crate::words;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    Single,
    Double,
    Command,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Operand<'a> {
    pub(super) id: Id,
    pub(super) word: &'a Word,
}

#[derive(Debug, Clone)]
pub(super) struct Operator<'a> {
    pub(super) text: Cow<'a, str>,
    pub(super) span: (usize, usize),
}

impl Operator<'_> {
    pub(super) fn is(&self, texts: &[&str]) -> bool {
        texts.contains(&self.text.as_ref())
    }

    pub(super) fn is_equality(&self) -> bool {
        self.is(&["=", "==", "!="])
    }

    pub(super) fn is_numeric(&self) -> bool {
        self.is(&["-eq", "-ne", "-lt", "-le", "-gt", "-ge"])
    }

    pub(super) fn is_order(&self) -> bool {
        self.is(&["<", ">", "<=", ">=", "\\<", "\\>", "\\<=", "\\>="])
    }
}

#[derive(Debug, Clone)]
pub(super) enum Term<'a> {
    Word(Operand<'a>),
    Unary(Operator<'a>, Operand<'a>),
    Binary(Operand<'a>, Operator<'a>, Operand<'a>),
    Join(Operator<'a>),
    Not(Operator<'a>),
}

#[derive(Debug)]
pub(super) struct Condition<'a> {
    pub(super) id: Id,
    pub(super) form: Form,
    pub(super) terms: Vec<Term<'a>>,
}

pub(super) fn all<'a>(script: &Script<'a>) -> Vec<Condition<'a>> {
    let doubles = script.commands().filter_map(|(id, command)| match command {
        Command::Test(_) => {
            let mut terms = Vec::new();
            for child in script.tree.children(id) {
                expression(script, child, &mut terms);
            }
            Some((
                id,
                Condition {
                    id,
                    form: Form::Double,
                    terms,
                },
            ))
        }
        _ => None,
    });
    let singles = script
        .named(&["[", "test"])
        .filter_map(|call| Some((call.id, single(script, call)?)));
    let mut found: Vec<_> = doubles.chain(singles).collect();
    found.sort_by_key(|(id, _)| *id);
    found.into_iter().map(|(_, condition)| condition).collect()
}

fn operand<'a>(script: &Script<'a>, id: Id) -> Option<Operand<'a>> {
    script.word_of(id).map(|word| Operand { id, word })
}

fn expression<'a>(script: &Script<'a>, id: Id, terms: &mut Vec<Term<'a>>) {
    let Some(Node::Test(tested)) = script.tree.node(id) else {
        return;
    };
    let mut children = script.tree.children(id);
    match tested {
        TestExpr::Word(_) => {
            terms.extend(
                children
                    .next()
                    .and_then(|id| operand(script, id))
                    .map(Term::Word),
            );
        }
        TestExpr::Paren(_) => children.for_each(|id| expression(script, id, terms)),
        TestExpr::Unary(unary) => {
            let Some(child) = children.next() else {
                return;
            };
            let start = offset(unary.op_pos);
            let text = script
                .text
                .get(start..)
                .and_then(|rest| rest.split([' ', '\t', '\n', '(', '\\']).next())
                .unwrap_or_default();
            let word = script
                .tree
                .children(child)
                .next()
                .and_then(|id| operand(script, id))
                .filter(|_| matches!(unary.x, TestExpr::Word(_)));
            match word {
                Some(word) if text.starts_with('-') => terms.push(Term::Unary(
                    Operator {
                        text: Cow::Borrowed(text),
                        span: (start, start + text.len()),
                    },
                    word,
                )),
                _ => {
                    if text.starts_with('!') && !matches!(unary.x, TestExpr::Paren(_)) {
                        terms.push(Term::Not(Operator {
                            text: Cow::Borrowed("!"),
                            span: (start, start + 1),
                        }));
                    }
                    expression(script, child, terms);
                }
            }
        }
        TestExpr::Binary(binary) => {
            let (Some(left), Some(right)) = (children.next(), children.next()) else {
                return;
            };
            let text = binary.op.text();
            let from = script.span(left).1;
            let gap = script
                .text
                .get(from..script.span(right).0)
                .and_then(|gap| gap.find(text));
            let start = from + gap.unwrap_or_default();
            let operator = Operator {
                text: Cow::Borrowed(text),
                span: (start, start + text.len()),
            };
            let word = |side: Id| {
                script
                    .tree
                    .children(side)
                    .next()
                    .and_then(|id| operand(script, id))
            };
            if matches!(text, "&&" | "||") {
                expression(script, left, terms);
                terms.push(Term::Join(operator));
                expression(script, right, terms);
            } else if let (Some(left), Some(right)) = (word(left), word(right)) {
                terms.push(Term::Binary(left, operator, right));
            }
        }
    }
}

const UNARY: &str = "abcdefghknoprstuvwxzGLNORS";

#[derive(Debug)]
pub(super) struct Piece<'a> {
    pub(super) span: (usize, usize),
    pub(super) is_quoted: bool,
    raw: &'a str,
    text: Option<String>,
    is_word: bool,
}

impl Piece<'_> {
    pub(super) fn is(&self, texts: &[&str]) -> bool {
        !self.is_quoted
            && self
                .text
                .as_deref()
                .is_some_and(|text| texts.contains(&text))
    }

    pub(super) const fn is_word(&self) -> bool {
        self.is_word
    }

    pub(super) fn is_unary(&self) -> bool {
        self.text
            .as_deref()
            .filter(|_| !self.is_quoted)
            .is_some_and(|text| {
                let mut letters = text.chars();
                letters.next() == Some('-')
                    && letters.next().is_some_and(|letter| UNARY.contains(letter))
                    && letters.next().is_none()
            })
    }

    pub(super) fn is_binary(&self) -> bool {
        self.text
            .as_deref()
            .is_some_and(|text| is_binary(text, self.is_word))
    }

    pub(super) fn split(&mut self, len: usize) -> usize {
        self.span.0 += len;
        self.raw = self.raw.get(len..).unwrap_or_default();
        self.is_quoted = self.raw.starts_with(['"', '\'']);
        self.text = self
            .text
            .take()
            .and_then(|text| text.get(len..).map(ToOwned::to_owned));
        self.span.0
    }

    pub(super) fn starts_glued(&self, sign: &str) -> bool {
        self.raw.len() > sign.len() && self.raw.starts_with(sign)
    }

    pub(super) fn glued_unary(&self) -> Option<usize> {
        let mut letters = self.raw.chars();
        let is_unary = letters.next() == Some('-')
            && letters.next().is_some_and(|letter| UNARY.contains(letter))
            && letters
                .next()
                .is_some_and(|letter| "$\"'`".contains(letter));
        is_unary.then_some(2)
    }

    pub(super) fn glued_binary(&self) -> Option<usize> {
        let sign = ["==", "=~", "!=", "="]
            .iter()
            .find(|sign| self.raw.starts_with(**sign))
            .filter(|sign| self.starts_glued(sign));
        let name = ["-eq", "-ne", "-lt", "-le", "-gt", "-ge"]
            .iter()
            .find(|name| {
                self.raw.strip_prefix(**name).is_some_and(|rest| {
                    !rest.is_empty() && !rest.starts_with(|letter: char| letter.is_alphabetic())
                })
            });
        sign.or(name).map(|sign| sign.len())
    }
}

fn is_binary(text: &str, is_word: bool) -> bool {
    let is_named = text.len() > 2
        && text.starts_with('-')
        && text.bytes().skip(1).all(|byte| byte.is_ascii_alphabetic());
    is_named
        || !is_word
        || matches!(
            text,
            "<" | ">" | "=" | "==" | "!=" | "=~" | "\\<" | "\\>" | "\\<=" | "\\>="
        )
}

pub(super) fn pieces<'a>(script: &Script<'a>, call: &Call<'a>) -> Option<(Vec<Piece<'a>>, usize)> {
    let mut found = Vec::new();
    let last = call.args().last().filter(|last| last.is("]"))?;
    let end = script.span(last.id).0;
    for arg in call.args().iter().filter(|arg| arg.id != last.id) {
        let raw = script.source(arg.id);
        found.push(Piece {
            span: script.span(arg.id),
            is_quoted: raw.starts_with(['"', '\'']),
            raw,
            text: if raw.starts_with('\\') {
                Some(raw.to_owned())
            } else {
                arg.literal.as_deref().map(ToOwned::to_owned)
            },
            is_word: true,
        });
    }
    for (id, redirect) in redirects(script, call) {
        let (start, _) = script.span(id);
        if start > end {
            continue;
        }
        let word = script.tree.children(id).next();
        let is_glued = |id: &Id| script.source(*id) == "=" && script.span(*id).0 == start + 1;
        let glued = if word.as_ref().is_some_and(is_glued) {
            "="
        } else {
            ""
        };
        let text = redirect.op.text();
        let is_operator = redirect.fd.is_none() && matches!(text, "<" | ">");
        found.push(Piece {
            span: (start, start + text.len() + glued.len()),
            is_quoted: false,
            raw: "",
            text: is_operator.then(|| format!("{text}{glued}")),
            is_word: false,
        });
        if let Some(word) = word.filter(|_| glued.is_empty()) {
            found.push(Piece {
                span: script.span(word),
                is_quoted: false,
                raw: "",
                text: None,
                is_word: true,
            });
        }
    }
    found.sort_by_key(|piece| piece.span);
    Some((found, end))
}

#[derive(Debug, Clone)]
struct Token<'a> {
    span: (usize, usize),
    word: Option<Operand<'a>>,
    text: Option<Cow<'a, str>>,
}

impl Token<'_> {
    fn is(&self, texts: &[&str]) -> bool {
        self.text
            .as_deref()
            .is_some_and(|text| texts.contains(&text))
    }

    fn is_unary(&self) -> bool {
        self.text.as_deref().is_some_and(|text| {
            text.len() > 1
                && text.starts_with('-')
                && text.bytes().skip(1).all(|byte| byte.is_ascii_alphabetic())
        })
    }

    fn is_binary(&self) -> bool {
        self.is(&[
            "=", "==", "!=", "=~", "<", ">", "<=", ">=", "\\<", "\\>", "\\<=", "\\>=",
        ]) || (self.is_unary() && self.text.as_deref().is_some_and(|text| text.len() > 2))
    }
}

fn tokens<'a>(script: &Script<'a>, call: &Call<'a>) -> Option<Vec<Token<'a>>> {
    let mut found = Vec::new();
    for arg in call.args() {
        let raw = script.source(arg.id);
        let text = if raw.starts_with('\\') && raw.contains(['<', '>']) {
            Some(Cow::Borrowed(raw))
        } else {
            arg.literal.clone()
        };
        found.push(Token {
            span: script.span(arg.id),
            word: Some(Operand {
                id: arg.id,
                word: arg.word?,
            }),
            text,
        });
    }
    if call.name == "[" {
        let last = found.pop()?;
        if !last.is(&["]"]) {
            return None;
        }
        for (id, redirect) in redirects(script, call) {
            let (start, end) = script.span(id);
            if start > last.span.0 {
                continue;
            }
            let text = redirect.op.text();
            if redirect.fd.is_some() || !matches!(text, "<" | ">") {
                return None;
            }
            let word = script
                .tree
                .children(id)
                .next()
                .and_then(|id| operand(script, id))?;
            let glued = words::literal(word.word).is_some_and(|text| text == "=")
                && script.span(word.id).0 == start + 1;
            if glued {
                found.push(Token {
                    span: (start, end),
                    word: None,
                    text: Some(Cow::Owned(format!("{text}="))),
                });
                continue;
            }
            found.push(Token {
                span: (start, start + 1),
                word: None,
                text: Some(Cow::Borrowed(text)),
            });
            found.push(Token {
                span: script.span(word.id),
                word: Some(word),
                text: words::literal(word.word),
            });
        }
        found.sort_by_key(|token| token.span);
    }
    Some(found)
}

fn redirects<'a>(script: &Script<'a>, call: &Call<'a>) -> Vec<(Id, &'a rasp_shell::ast::Redirect)> {
    script
        .tree
        .children(call.stmt)
        .filter_map(|id| match script.tree.node(id)? {
            Node::Redirect(redirect) if script.tree.role(id) == Role::Redirect => {
                Some((id, redirect))
            }
            _ => None,
        })
        .collect()
}

fn single<'a>(script: &Script<'a>, call: &Call<'a>) -> Option<Condition<'a>> {
    let tokens = tokens(script, call)?;
    let mut terms = Vec::new();
    let mut at = 0;
    let operator = |token: &Token<'a>| Operator {
        text: token.text.clone().unwrap_or_default(),
        span: token.span,
    };
    while let Some(token) = tokens.get(at) {
        at += 1;
        let next = tokens.get(at);
        let after = tokens.get(at + 1);
        if token.is(&["!", "(", ")"]) && next.is_none_or(|next| !next.is_binary()) {
            if token.is(&["!"]) && next.is_some() {
                terms.push(Term::Not(operator(token)));
            }
            continue;
        }
        if token.is(&["-a", "-o"])
            && matches!(terms.last(), Some(term) if !matches!(term, Term::Join(_) | Term::Not(_)))
        {
            terms.push(Term::Join(operator(token)));
        } else if let Some(word) = next.filter(|_| token.is_unary()).and_then(|next| next.word) {
            terms.push(Term::Unary(operator(token), word));
            at += 1;
        } else if let (Some(left), Some(next), Some(right)) = (
            token.word,
            next.filter(|next| next.is_binary()),
            after.and_then(|after| after.word),
        ) {
            terms.push(Term::Binary(left, operator(next), right));
            at += 2;
        } else {
            terms.push(Term::Word(token.word?));
        }
    }
    Some(Condition {
        id: call.id,
        form: if call.name == "[" {
            Form::Single
        } else {
            Form::Command
        },
        terms,
    })
}
