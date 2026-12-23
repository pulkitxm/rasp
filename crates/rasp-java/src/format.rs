/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::ast::{Ast, Data, Id};
use crate::comments::CommentsHelper;
use crate::edit::{Replacement, apply};
use crate::input::{Input, TokKind};
use crate::layout::TokRange;

use crate::text::{is_guava_whitespace, line_separator};
use crate::token::{Lexed, SyntaxError};
use crate::visit::Visitor;
use crate::{Options, Style, check, cleanup, imports, lexer, modifiers, parser, unused, wrap};
use std::cell::Cell;
use std::ops::Range;

const MAX_RUNS: usize = 8;
pub const MAX_WIDTH: i32 = 100;

#[derive(Debug)]
pub struct Parsed<'s> {
    pub source: &'s str,
    pub lexed: Lexed,
    pub ast: Ast<'s>,
    pub root: Id,
    pub input: Input<'s>,
}

impl<'s> Parsed<'s> {
    pub fn new(source: &'s str) -> Result<Self, SyntaxError> {
        let lexed = lexer::lex(source)?;
        let (ast, root) = parser::parse(source, &lexed)?;
        let input = Input::new(source, &lexed);
        Ok(Self {
            source,
            lexed,
            ast,
            root,
            input,
        })
    }

    pub fn layout(
        &self,
        options: &Options,
        wanted: &[Range<usize>],
    ) -> Result<Vec<Replacement>, SyntaxError> {
        let input = &self.input;
        let mut visitor = Visitor::new(&self.ast, input, options.multiplier());
        visitor.scan(self.root);
        visitor
            .builder
            .sync(u32::try_from(self.source.len()).unwrap_or(u32::MAX));
        visitor.builder.drain();
        if let Some((offset, message)) = visitor.builder.error.take() {
            return Err(SyntaxError { offset, message });
        }
        let mut markdown_positions = visitor.markdown_positions;
        markdown_positions.sort_unstable();
        let built = visitor.builder.build();
        let comments = CommentsHelper {
            source: self.source,
            format_javadoc: options.format_javadoc,
            markdown_positions: &markdown_positions,
            max_width: MAX_WIDTH,
            kept: if options.wrap_import_comments {
                0..0
            } else {
                self.imports()
            },
            broken_javadoc: Cell::new(None),
        };
        let ranges: Vec<TokRange> = wanted
            .iter()
            .filter_map(|range| self.token_range(range))
            .collect();
        let output = built.solve(input, &comments, MAX_WIDTH);
        if let Some(offset) = comments.broken_javadoc.get() {
            return Err(SyntaxError {
                offset,
                message: "this doc comment cannot be formatted".to_owned(),
            });
        }
        Ok(output.replacements(&ranges, line_separator(self.source)))
    }

    fn imports(&self) -> Range<u32> {
        let Data::CompilationUnit { imports, .. } = &self.ast[self.root].data else {
            return 0..0;
        };
        let place = |id: &Id| &self.ast[*id];
        let start = imports.first().map_or(0, |id| place(id).start);
        let end = imports.last().map_or(0, |id| place(id).end);
        let line = self.source[end as usize..].lines().next();
        let line = u32::try_from(line.unwrap_or_default().len()).unwrap_or(0);
        start..end + line
    }

    fn token_range(&self, wanted: &Range<usize>) -> Option<TokRange> {
        let input = &self.input;
        let end_index = i32::try_from(input.last_index).unwrap_or(i32::MAX);
        let touches_end = self.source[wanted.end..]
            .trim_start_matches(is_guava_whitespace)
            .is_empty();
        let mut enclosed = input.tokens.iter().filter(|token| {
            let start = input.first_numbered(token).start as usize;
            let end = input.last_numbered(token).end as usize;
            token.tok.kind != TokKind::Eof
                && start < end
                && start < wanted.end
                && end > wanted.start
        });
        let index =
            |token: &crate::input::Token| i32::try_from(token.tok.index.unwrap_or(0)).unwrap_or(0);
        let Some(first) = enclosed.next() else {
            return touches_end.then_some((end_index, end_index + 1));
        };
        let last = enclosed.next_back().unwrap_or(first);
        let high = if touches_end { end_index } else { index(last) };
        Some((index(first), high + 1))
    }
}

type Pass = fn(&Parsed, &Options) -> Result<Vec<Replacement>, SyntaxError>;

const PASSES: [Pass; 4] = [
    |parsed, options| {
        Ok(if options.remove_unused_imports {
            unused::find(parsed)
        } else {
            Vec::new()
        })
    },
    |parsed, _| Ok(cleanup::find(parsed)),
    |parsed, _| Ok(modifiers::find(&parsed.input)),
    |parsed, options| {
        if options.sort_imports {
            imports::find(parsed.source, &parsed.lexed, options.style)
        } else {
            Ok(Vec::new())
        }
    },
];

fn run(source: &str, options: &Options) -> Result<String, SyntaxError> {
    let mut contents = source.to_owned();
    let mut passes = PASSES.iter();
    let formatted = loop {
        let parsed = Parsed::new(&contents)?;
        let mut changed = None;
        for pass in passes.by_ref() {
            let replacements = pass(&parsed, options)?;
            if !replacements.is_empty() {
                changed = Some(apply(&contents, &replacements));
                break;
            }
        }
        match changed {
            Some(text) => contents = text,
            None => {
                break apply(
                    &contents,
                    &parsed.layout(options, std::slice::from_ref(&(0..contents.len())))?,
                );
            }
        }
    };
    if options.reflow_long_strings {
        wrap::wrap(&formatted, options)
    } else {
        Ok(formatted)
    }
}

/// # Errors
///
/// Returns the first syntax error, or the reason why the file cannot be formatted safely.
pub fn format_once(source: &str, options: &Options) -> Result<String, SyntaxError> {
    let formatted = run(source, options)?;
    check::same_meaning(source, &formatted)?;
    Ok(formatted)
}

fn settle(source: &str, options: &Options) -> Result<Option<String>, SyntaxError> {
    let mut formatted = run(source, options)?;
    if formatted == source {
        return Ok(Some(formatted));
    }
    check::same_meaning(source, &formatted)?;
    for _ in 0..MAX_RUNS {
        let unstable = |error: SyntaxError| SyntaxError {
            offset: 0,
            message: format!(
                "the formatted file cannot be formatted again: {}",
                error.message
            ),
        };
        let again = run(&formatted, options).map_err(unstable)?;
        if again == formatted {
            return Ok(Some(formatted));
        }
        check::same_meaning(&formatted, &again).map_err(unstable)?;
        formatted = again;
    }
    Ok(None)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formatted {
    pub text: String,
    pub left_off: Option<&'static str>,
}

/// # Errors
///
/// Returns the first syntax error, or the reason why the file cannot be formatted safely.
pub fn format(source: &str, options: &Options) -> Result<String, SyntaxError> {
    format_reporting(source, options).map(|formatted| formatted.text)
}

const fn left_off(javadoc: bool, reflow: bool) -> Option<&'static str> {
    match (javadoc, reflow) {
        (true, true) => Some("Javadoc formatting and long string reflow"),
        (true, false) => Some("Javadoc formatting"),
        (false, true) => Some("long string reflow"),
        (false, false) => None,
    }
}

/// # Errors
///
/// Returns the first syntax error, or the reason why the file cannot be formatted safely.
pub fn format_reporting(source: &str, options: &Options) -> Result<Formatted, SyntaxError> {
    if source.is_empty() {
        return Ok(Formatted {
            text: String::new(),
            left_off: None,
        });
    }
    for (format_javadoc, reflow_long_strings) in
        [(true, true), (false, true), (true, false), (false, false)]
    {
        let left_off = left_off(
            options.format_javadoc && !format_javadoc,
            options.reflow_long_strings && !reflow_long_strings,
        );
        let options = Options {
            format_javadoc: format_javadoc && options.format_javadoc,
            reflow_long_strings: reflow_long_strings && options.reflow_long_strings,
            ..*options
        };
        let on_one_line = Options {
            wrap_import_comments: false,
            ..options
        };
        let settled = settle(source, &options)
            .or_else(|error| settle(source, &on_one_line).map_err(|_| error))?;
        if let Some(text) = settled {
            return Ok(Formatted { text, left_off });
        }
    }
    Err(SyntaxError {
        offset: 0,
        message: "formatting this file again keeps changing it, so it is left as it is".to_owned(),
    })
}

impl Options {
    const fn multiplier(&self) -> i32 {
        match self.style {
            Style::Google => 1,
            Style::Aosp => 2,
        }
    }
}
