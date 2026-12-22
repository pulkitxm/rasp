mod buffer;
mod characters;
mod comment;
pub mod config;
mod config_file;
mod context;
mod convenience;
mod doc_comment;
mod dump;
pub mod ignore;
mod json5;
mod lengths;
mod location;
mod mask;
mod printer;
mod rules;
mod safety;
mod stream;
mod token;
mod verbatim;

use std::fmt;

use crate::arena::Arena;
use crate::operators::fold_all;
use crate::parser::{ParseError, parse_source_file};
use crate::syntax::{Raw, SyntaxNode};
use config::Configuration;
use context::Context;
use location::SourceLocations;

const BYTE_ORDER_MARK: char = '\u{feff}';

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormatError {
    InvalidSyntax {
        line: usize,
        column: usize,
        message: String,
    },
    Unsafe(String),
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSyntax {
                line,
                column,
                message,
            } => write!(f, "{line}:{column}: {message}"),
            Self::Unsafe(message) => write!(f, "formatting is not safe: {message}"),
        }
    }
}

impl std::error::Error for FormatError {}

impl FormatError {
    fn invalid_syntax(source: &str, error: ParseError) -> Self {
        let locations = SourceLocations::new(source);
        Self::InvalidSyntax {
            line: locations.line(error.offset),
            column: locations.column(error.offset),
            message: error.message,
        }
    }
}

pub fn format(source: &str, config: &Configuration) -> Result<String, FormatError> {
    with_transformed(source, config, |context, transformed| {
        let tokens = stream::token_stream(context, source, context.arena.root(transformed));
        let output = printer::print(context, source, &tokens);
        check_output(transformed, &output)?;
        Ok(output)
    })
}

pub fn format_with_rules_only(source: &str, config: &Configuration) -> Result<String, FormatError> {
    with_transformed(source, config, |context, transformed| {
        Ok(context.arena.root(transformed).description())
    })
}

pub fn dump_token_stream(source: &str, config: &Configuration) -> Result<String, FormatError> {
    with_transformed(source, config, |context, transformed| {
        let tokens = stream::token_stream(context, source, context.arena.root(transformed));
        Ok(dump::dump_tokens(config, &tokens))
    })
}

fn with_transformed(
    source: &str,
    config: &Configuration,
    write: impl FnOnce(&Context<'_>, Raw<'_>) -> Result<String, FormatError>,
) -> Result<String, FormatError> {
    let original = source;
    let source = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
    if source.is_empty() {
        return Ok(original.to_owned());
    }
    let arena = Arena::new();
    let source_file = parse_source_file(&arena, source)
        .map_err(|error| FormatError::invalid_syntax(source, error))?;
    let folded = fold_all(source_file.syntax());
    let context = Context::new(&arena, config, source, folded);
    let transformed = rules::rewrite(&context, folded);
    write(&context, transformed.raw())
}

fn check_output(transformed: Raw<'_>, output: &str) -> Result<(), FormatError> {
    let arena = Arena::new();
    let source_file = parse_source_file(&arena, output).map_err(|error| {
        FormatError::Unsafe(format!(
            "the result has an error: {}",
            FormatError::invalid_syntax(output, error)
        ))
    })?;
    safety::check_same_code(transformed, source_file.syntax().raw()).map_err(FormatError::Unsafe)
}
