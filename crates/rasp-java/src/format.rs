/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::ast::{Ast, Data, Id};
use crate::comments::CommentsHelper;
use crate::edit::{Replacement, apply};
use crate::input::{Input, TokKind};
use crate::layout::TokRange;
use crate::output::MAX_INDENT;

use crate::text::{is_guava_whitespace, line_separator};
use crate::token::{Lexed, SyntaxError};
use crate::visit::Visitor;
use crate::{Options, Style, check, cleanup, imports, lexer, modifiers, parser, unused, wrap};
use std::cell::Cell;
use std::ops::Range;

const MAX_AGAIN: usize = 6;
const MAX_RUNS: usize = 16;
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
        if output.too_deep() {
            return Err(SyntaxError {
                offset: 0,
                message: format!(
                    "the formatted code would be indented more than {MAX_INDENT} columns"
                ),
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

fn settle(
    source: &str,
    options: &Options,
    runs: &mut Runs,
) -> Result<Option<String>, SyntaxError> {
    let Some(mut formatted) = runs.run(source, options)? else {
        return Ok(None);
    };
    if formatted == source {
        return Ok(Some(formatted));
    }
    check::same_meaning(source, &formatted)?;
    for _ in 0..MAX_AGAIN {
        let unstable = |error: SyntaxError| SyntaxError {
            offset: 0,
            message: format!(
                "the formatted file cannot be formatted again: {}",
                error.message
            ),
        };
        let Some(again) = runs.run(&formatted, options).map_err(unstable)? else {
            break;
        };
        if again == formatted {
            return Ok(Some(formatted));
        }
        check::same_meaning(&formatted, &again).map_err(unstable)?;
        formatted = again;
    }
    Ok(None)
}

struct Runs {
    left: usize,
}

impl Runs {
    fn run(&mut self, source: &str, options: &Options) -> Result<Option<String>, SyntaxError> {
        let Some(left) = self.left.checked_sub(1) else {
            return Ok(None);
        };
        self.left = left;
        run(source, options).map(Some)
    }
}

/// # Errors
///
/// Returns the first syntax error, or the reason why the file cannot be formatted safely.
pub fn format(source: &str, options: &Options) -> Result<String, SyntaxError> {
    if source.is_empty() {
        return Ok(String::new());
    }
    let mut runs = Runs { left: MAX_RUNS };
    for (format_javadoc, reflow_long_strings) in
        [(true, true), (false, true), (true, false), (false, false)]
    {
        let options = Options {
            format_javadoc: format_javadoc && options.format_javadoc,
            reflow_long_strings: reflow_long_strings && options.reflow_long_strings,
            ..*options
        };
        let on_one_line = Options {
            wrap_import_comments: false,
            ..options
        };
        let settled = settle(source, &options, &mut runs)
            .or_else(|error| settle(source, &on_one_line, &mut runs).map_err(|_| error))?;
        if let Some(formatted) = settled {
            return Ok(formatted);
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

#[cfg(test)]
mod tests {
    use super::{MAX_AGAIN, MAX_RUNS, Options, Runs, format, settle};

    const GROWS: &str = "/**\n * Config {@code {\n *\n * \"a\": 1}}\n */\nclass A {}\n";

    fn spent(source: &str, left: usize) -> (Result<Option<String>, String>, usize) {
        let mut runs = Runs { left };
        let settled = settle(source, &Options::default(), &mut runs);
        (settled.map_err(|error| error.message), left - runs.left)
    }

    #[test]
    fn spent_runs_give_up_instead_of_writing() {
        let source = "class A{int x;}\n";
        assert_eq!(spent(source, 0), (Ok(None), 0));
        assert_eq!(spent(source, 1), (Ok(None), 1));
        let written = "class A {\n  int x;\n}\n".to_owned();
        assert_eq!(spent(source, 2), (Ok(Some(written)), 2));
    }

    #[test]
    fn a_growing_comment_costs_a_few_runs_and_is_never_written() {
        assert_eq!(spent(GROWS, MAX_RUNS), (Ok(None), MAX_AGAIN + 1));
        let formatted = format(GROWS, &Options::default()).map_err(|error| error.message);
        assert_eq!(formatted.as_deref(), Ok(GROWS));
    }
}
