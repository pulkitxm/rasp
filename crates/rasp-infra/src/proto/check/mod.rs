/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod def;
mod file;
mod path;
mod range;
mod types;
mod value;

use super::noun::{Noun, Place};
use super::token::{Span, TokenId, Tokens};
use super::tree::{Decl, Def, Diagnostic, File};
use crate::limit;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Syntax {
    Proto2,
    Proto3,
    Edition2023,
    Edition2024,
    Edition2026,
}

#[derive(Clone, Copy)]
struct Parent<'f> {
    noun: Noun,
    def: Option<&'f Def>,
}

struct Checker<'f> {
    tokens: &'f Tokens<'f>,
    errors: Vec<Diagnostic>,
    others: Vec<Diagnostic>,
    syntax: Option<Syntax>,
    import_option: bool,
    messages: usize,
}

fn run<'f>(file: &'f File<'_>) -> Checker<'f> {
    let mut checker = Checker {
        tokens: &file.tokens,
        errors: file.errors.clone(),
        others: Vec::new(),
        syntax: None,
        import_option: false,
        messages: 0,
    };
    checker.file(&file.decls);
    checker
}

fn sorted(mut errors: Vec<Diagnostic>) -> Vec<Diagnostic> {
    errors.sort_by(|a, b| {
        (a.span.start, &a.message, a.span.end).cmp(&(b.span.start, &b.message, b.span.end))
    });
    errors.dedup();
    errors
}

#[must_use]
pub fn check(file: &File<'_>) -> Vec<Diagnostic> {
    let mut checker = run(file);
    checker.errors.append(&mut checker.others);
    sorted(checker.errors)
}

pub(super) fn syntax_error(file: &File<'_>) -> Option<Diagnostic> {
    sorted(run(file).errors).into_iter().next()
}

impl Syntax {
    fn from_name(name: &[u8]) -> Option<Self> {
        match name {
            b"proto2" => Some(Self::Proto2),
            b"proto3" => Some(Self::Proto3),
            b"2023" => Some(Self::Edition2023),
            b"2024" => Some(Self::Edition2024),
            b"2026" => Some(Self::Edition2026),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Proto2 => "\"proto2\"",
            Self::Proto3 => "\"proto3\"",
            Self::Edition2023 => "Edition 2023",
            Self::Edition2024 => "Edition 2024",
            Self::Edition2026 => "Edition 2026",
        }
    }

    fn is_edition(self) -> bool {
        self >= Self::Edition2023
    }
}

impl<'f> Checker<'f> {
    fn error(&mut self, span: impl Into<Option<Span>>, message: impl Into<String>) {
        if let Some(span) = span.into() {
            self.errors.push(Diagnostic {
                span,
                message: message.into(),
            });
        }
    }

    fn other(&mut self, span: impl Into<Option<Span>>, message: impl Into<String>) {
        if let Some(span) = span.into() {
            self.others.push(Diagnostic {
                span,
                message: message.into(),
            });
        }
    }

    fn syntax(&self) -> Syntax {
        self.syntax.unwrap_or(Syntax::Proto2)
    }

    fn unexpected(&mut self, span: impl Into<Option<Span>>, got: Noun, place: Place) {
        self.error(span, format!("unexpected {got} {place}"));
    }

    fn has_options(&mut self, what: Noun, options: Span) {
        let options_noun = Noun::CompactOptions;
        self.error(options, format!("{what} cannot specify {options_noun}"));
    }

    fn bad_nest(&mut self, child: Span, what: Noun, parent: Noun) {
        let relation = if parent == Noun::TopLevel {
            "at"
        } else {
            "within"
        };
        self.error(child, format!("unexpected {what} {relation} {parent}"));
    }

    fn unexpected_modifier(&mut self, modifier: TokenId, place: Place) {
        let text = self.tokens.text(modifier);
        let span = self.tokens.span(modifier);
        self.error(span, format!("unexpected `{text}` modifier {place}"));
    }

    fn decl(&mut self, parent: Parent<'f>, decl: &'f Decl) {
        if limit::step() {
            return;
        }
        let span = decl.span(self.tokens);
        let noun = Noun::of_decl(self.tokens, decl);
        match decl {
            Decl::Empty(_) => {}
            Decl::Syntax(_) | Decl::Package(_) => self.bad_nest(span, noun, parent.noun),
            Decl::Import(import) => self.import(parent, import),
            Decl::Range(range) => self.range(parent, range),
            Decl::Body(body) => {
                self.unexpected(span, Noun::Body, parent.noun.within());
                for decl in &body.decls {
                    self.decl(parent, decl);
                }
            }
            Decl::Def(def) => {
                self.def(parent, def, noun);
                let nests = matches!(noun, Noun::Message | Noun::Group);
                self.messages += usize::from(nests);
                self.message_depth(noun, def);
                let inner = Parent {
                    noun,
                    def: Some(def),
                };
                for decl in def.body.iter().flat_map(|body| &body.decls) {
                    self.decl(inner, decl);
                }
                self.messages = self.messages.saturating_sub(usize::from(nests));
            }
        }
    }
}
