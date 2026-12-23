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
pub(crate) use text::escape_of;
pub use text::string_value;
pub use token::{Cursor, Span, TokenId, TokenKind, Tokens};

use crate::Error;
use crate::limit;
use guard::{compare, find_unsafe};
use tree::{Decl, DefKind, Diagnostic, File};

const MAX_PASSES: usize = 4;

fn is_corrupt(file: &File<'_>) -> bool {
    file.decls
        .iter()
        .any(|decl| matches!(decl, Decl::Def(def) if def.kind == DefKind::Invalid))
}

fn settle(file: &File<'_>) -> Result<String, Diagnostic> {
    let unsettled = || Diagnostic {
        span: Span::at(0),
        message: "formatting does not settle on one result".to_owned(),
    };
    let mut current = printer::print(file);
    if current == file.tokens.source() {
        return Ok(current);
    }
    for _ in 0..MAX_PASSES {
        if limit::look() {
            break;
        }
        let printed = parse(&current).map_err(|_| unsettled())?;
        compare(file, &printed)?;
        let next = printer::print(&printed);
        if next == current && !is_corrupt(&printed) {
            return Ok(current);
        }
        current = next;
    }
    Err(unsettled())
}

pub fn format(text: &str) -> Result<String, Error> {
    let file = parse(text)?;
    if let Some(error) = check::syntax_error(&file) {
        return Err(file.error_at(error.span.start, error.message));
    }
    let mut packages = file.decls.iter().filter_map(|decl| match decl {
        Decl::Package(package) => Some(package.span(&file.tokens).start),
        _ => None,
    });
    if let Some(second) = packages.nth(1) {
        return Err(file.error_at(second, "unexpected `package` declaration".to_owned()));
    }
    let result = if is_corrupt(&file) {
        Err(Diagnostic {
            span: Span::at(0),
            message: "parse failed".to_owned(),
        })
    } else {
        find_unsafe(&file).map_or_else(|| settle(&file), Err)
    };
    result.map_err(|refusal| file.error_at(refusal.span.start, refusal.message))
}
