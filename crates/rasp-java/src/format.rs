/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use crate::ast::{Ast, Data, Id};
use crate::comments::CommentsHelper;
use crate::edit::{Replacement, apply};
use crate::input::{Input, TokKind};
use crate::layout::TokRange;

use crate::text::{is_guava_whitespace, line_separator, lines, width};
use crate::token::{Lexed, SyntaxError, TokenKind};
use crate::visit::Visitor;
use crate::{Options, Style, check, cleanup, imports, lexer, modifiers, parser, unused, wrap};
use std::borrow::Cow;
use std::cell::Cell;
use std::ops::Range;

const MAX_RUNS: usize = 8;
pub const MAX_WIDTH: i32 = 100;
pub const WIDEST: i32 = crate::layout::MAX_LINE_WIDTH - 1;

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
        let tokens = self.lexed.tokens.iter();
        let member = tokens.clone().zip(tokens.skip(1)).find(|(number, dot)| {
            number.kind == TokenKind::IntLiteral && dot.kind == TokenKind::Dot
        });
        if let Some((_, dot)) = member {
            return Err(SyntaxError {
                offset: dot.start,
                message: "an integer has no members".to_owned(),
            });
        }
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
            max_width: options.max_width,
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
        let output = built.solve(input, &comments, options.max_width);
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
        if options.remove_unused_imports {
            unused::find(parsed)
        } else {
            Ok(Vec::new())
        }
    },
    |parsed, options| {
        Ok(if options.clean_up {
            cleanup::find(parsed)
        } else {
            Vec::new()
        })
    },
    |parsed, _| Ok(modifiers::find(&parsed.input)),
    |parsed, options| {
        if options.sort_imports {
            let order = options.import_order.unwrap_or(options.style);
            imports::find(parsed.source, &parsed.lexed, order)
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

enum Runs {
    Settle(String),
    Circle(String),
    Refused(SyntaxError),
    GoOn,
}

fn calmest(circle: Vec<String>) -> Option<String> {
    let widest = |text: &str| lines(text).map(width).max();
    circle
        .into_iter()
        .min_by(|left, right| (widest(left), left).cmp(&(widest(right), right)))
}

fn unstable(error: &SyntaxError) -> SyntaxError {
    SyntaxError {
        offset: 0,
        message: format!(
            "the formatted file cannot be formatted again: {}",
            error.message
        ),
    }
}

fn settle(source: &str, options: &Options) -> Result<Runs, SyntaxError> {
    let mut formatted = run(source, options)?;
    if formatted == source {
        return Ok(Runs::Settle(formatted));
    }
    check::same_meaning(source, &formatted)?;
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..MAX_RUNS {
        let again = run(&formatted, options).and_then(|again| {
            check::same_meaning(&formatted, &again)?;
            Ok(again)
        });
        let again = match again {
            Ok(again) => again,
            Err(error) => return Ok(Runs::Refused(unstable(&error))),
        };
        if again == formatted {
            return Ok(Runs::Settle(formatted));
        }
        let known = seen.iter().position(|old| *old == again);
        seen.push(std::mem::replace(&mut formatted, again));
        if let Some(at) = known {
            return Ok(calmest(seen.split_off(at)).map_or(Runs::GoOn, Runs::Circle));
        }
    }
    Ok(Runs::GoOn)
}

fn settle_somehow(source: &str, options: &Options) -> Result<Runs, SyntaxError> {
    let mut circle = Runs::GoOn;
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
        let is_refused =
            |runs: &Result<Runs, SyntaxError>| matches!(runs, Err(_) | Ok(Runs::Refused(_)));
        let mut runs = settle(source, &options);
        if is_refused(&runs) {
            let others = settle(source, &on_one_line);
            if !is_refused(&others) {
                runs = others;
            }
        }
        let runs = runs?;
        match (&runs, &circle) {
            (Runs::Settle(_), _) => return Ok(runs),
            (Runs::Circle(_), Runs::GoOn | Runs::Refused(_)) | (Runs::Refused(_), Runs::GoOn) => {
                circle = runs;
            }
            _ => {}
        }
    }
    Ok(circle)
}

/// # Errors
///
/// Returns the first syntax error, or the reason why the file cannot be formatted safely.
pub fn format(source: &str, options: &Options) -> Result<String, SyntaxError> {
    if source.is_empty() {
        return Ok(String::new());
    }
    let mut source = Cow::Borrowed(source);
    for _ in 0..MAX_RUNS {
        match settle_somehow(&source, options)? {
            Runs::Settle(formatted) => return Ok(formatted),
            Runs::Circle(formatted) if formatted == source => return Ok(formatted),
            Runs::Circle(formatted) => source = formatted.into(),
            Runs::Refused(error) => return Err(error),
            Runs::GoOn => break,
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
