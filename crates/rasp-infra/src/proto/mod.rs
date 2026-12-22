/*!
Derived from protocompile and buf, changed and rewritten in Rust.
Copyright 2020-2026 Buf Technologies, Inc.
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

mod chars;
mod check;
mod doc;
mod guard;
mod keyword;
mod lexer;
mod noun;
mod number;
mod parser;
mod printer;
mod text;
mod token;
pub mod tree;
mod trivia;

pub use check::check;
pub use keyword::Keyword;
pub use number::Number;
pub use parser::parse;
pub use text::string_value;
pub use token::{Cursor, Span, TokenId, TokenKind, Tokens};

use crate::Error;
use guard::{Meaning, reject_unknown};
use tree::{Decl, DefKind, File};

const MAX_PASSES: usize = 4;

fn reject_corrupt(file: &File<'_>) -> Result<(), Error> {
    let corrupt = |decl: &Decl| matches!(decl, Decl::Def(def) if def.kind == DefKind::Invalid);
    if !file.decls.iter().any(corrupt) {
        return Ok(());
    }
    let errors = check(file);
    let first = errors.first();
    Err(file.error_at(
        first.map_or(0, |error| error.span.start),
        first.map_or("parse failed", |error| &error.message),
    ))
}

pub fn format(text: &str) -> Result<String, Error> {
    let file = parse(text)?;
    reject_corrupt(&file)?;
    reject_unknown(&file)?;
    let mut current = printer::print(&file);
    for _ in 0..MAX_PASSES {
        let printed = parse(&current)?;
        let next = printer::print(&printed);
        if next == current {
            Meaning::of(&file).compare(&file, &Meaning::of(&printed))?;
            return Ok(current);
        }
        current = next;
    }
    Err(file.error_at(0, "formatting does not settle on one result"))
}
