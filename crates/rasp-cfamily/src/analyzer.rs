/*! The driver shared by all passes, ported from `clang/lib/Format/TokenAnalyzer.cpp` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

mod reuse;

use self::reuse::Reuse;
use crate::budget::{self, is_spent};
use crate::kinds::{Kind, LangOpts};
use crate::lexer::FormatTokenLexer;
use crate::line::Line;
use crate::macros::{Gap, LITERAL, Piece, Source, Statements, may_quote};
use crate::objc_header::{Outlook, starts_with_an_operator};
use crate::parser::UnwrappedLineParser;
use crate::replacements::Replacements;
use crate::style::{FormatStyle, RemoveParenthesesStyle};
use crate::token::{Arenas, Tok};
use typed_arena::Arena;

#[derive(Debug, Clone, Copy)]
pub struct Env<'a> {
    pub code: &'a str,
    pub file_name: &'a str,
    pub first_start_column: u32,
    pub next_start_column: u32,
    pub last_start_column: u32,
}

impl<'a> Env<'a> {
    pub const fn new(code: &'a str, file_name: &'a str) -> Self {
        Self {
            code,
            file_name,
            first_start_column: 0,
            next_start_column: 0,
            last_start_column: 0,
        }
    }
}

pub struct Context<'a, 'r> {
    pub arenas: &'a Arenas<'a>,
    pub env: Env<'a>,
    pub tokens: &'r [Tok<'a>],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeptLines {
    None,
    Finished,
    All,
}

pub trait Analyzer {
    fn analyze<'a>(
        &mut self,
        context: &Context<'a, '_>,
        style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32);

    fn outlook(&self, _tokens: &[Tok<'_>]) -> Outlook {
        Outlook::Open
    }

    fn kept_lines(&self) -> KeptLines {
        KeptLines::Finished
    }

    fn is_done(&self) -> bool {
        false
    }
}

pub fn process(
    env: &Env<'_>,
    style: &FormatStyle,
    skip_annotation: bool,
    analyzer: &mut impl Analyzer,
) -> (Replacements, u32) {
    let arenas = Arenas::default();
    let held = budget::held();
    let result = process_in(&arenas, env, style, skip_annotation, analyzer);
    budget::restore(held);
    result
}

fn pieces<'t, 'a>(tokens: &'t [Tok<'a>]) -> impl Iterator<Item = Piece<'a>> + 't {
    let mut is_directive = false;
    tokens.iter().enumerate().map(move |(index, tok)| {
        if index == 0 || tok.has_unescaped_newline.get() {
            is_directive = tok.is(Kind::Hash);
        }
        if tok.is(Kind::Comment) {
            Piece::Comment
        } else if is_directive || tok.is(Kind::Eof) {
            Piece::Directive
        } else if tok.is_string_literal() {
            Piece::Code(LITERAL)
        } else {
            Piece::Code(tok.text.get())
        }
    })
}

fn keep_quoted_text(code: &str, lang: LangOpts, tokens: &[Tok<'_>]) {
    let strings = Arena::new();
    let spelled = Source::read(code, lang, &strings).spelled();
    let mut spelled = spelled.iter().peekable();
    let mut follows_comment = false;
    for tok in tokens {
        let at = tok.loc.get() as usize;
        while spelled.next_if(|word| word.end <= at).is_some() {}
        let is_comment = tok.is(Kind::Comment);
        let was_comment = std::mem::replace(&mut follows_comment, is_comment);
        let Some(word) = spelled.peek().filter(|word| word.start <= at) else {
            continue;
        };
        if is_comment {
            continue;
        }
        let gap = if word.start == at {
            word.gap
        } else {
            Gap::Touching
        };
        tok.is_quoted.set(true);
        let is_on_the_next_line = word.starts_a_body && tok.newlines_before.get() > 0;
        if word.holds_statements && (gap != Gap::Free || is_on_the_next_line) {
            tok.finalized.set(true);
        }
        if !was_comment {
            tok.kept_gap.set(Some(gap));
        }
    }
}

fn process_in<'a>(
    arenas: &'a Arenas<'a>,
    env: &Env<'a>,
    style: &FormatStyle,
    skip_annotation: bool,
    analyzer: &mut impl Analyzer,
) -> (Replacements, u32) {
    let mut style = style.clone();
    let tokens = FormatTokenLexer::new(arenas, env.code, env.first_start_column, &style).lex();
    let outlook = analyzer.outlook(&tokens);
    if outlook == Outlook::Nothing {
        return (Replacements::default(), 0);
    }
    if !skip_annotation && may_quote(env.code) {
        keep_quoted_text(env.code, LangOpts::new(&style), &tokens);
    }
    let mut parser =
        UnwrappedLineParser::new(arenas, &style, env.first_start_column, tokens.clone());
    if style.insert_braces || style.remove_braces_llvm {
        let source = Source::read(env.code, LangOpts::new(&style), &arenas.strings);
        let loops = style.loop_macros().collect();
        parser = parser.with_statements(Statements::read(pieces(&tokens), &source.names(), &loops));
    }
    if style.remove_parentheses != RemoveParenthesesStyle::Leave || style.remove_semicolon {
        let source = Source::read(env.code, LangOpts::new(&style), &arenas.strings);
        let quoted = if may_quote(env.code) {
            source.places_of_quoted_macros()
        } else {
            Vec::new()
        };
        parser = parser.with_defined_macros(source.defined(), &quoted);
    }
    let runs = parser.parse();
    if outlook == Outlook::OnlyWhereALineStarts
        && !runs
            .iter()
            .flatten()
            .any(|line| starts_with_an_operator(line.unwrapped()))
    {
        return (Replacements::default(), 0);
    }
    let mut result = Replacements::default();
    let mut penalty = 0_u32;
    let context = Context {
        arenas,
        env: *env,
        tokens: &tokens,
    };
    let mut reuse = Reuse::new(analyzer.kept_lines());
    for (index, run) in runs.iter().enumerate() {
        let mut lines = Vec::with_capacity(run.len());
        {
            let mut annotator = reuse.start_run(&style);
            for line in run {
                if is_spent() {
                    return (Replacements::default(), 0);
                }
                lines.push(if skip_annotation {
                    line.annotated(arenas)
                } else {
                    reuse.annotate(arenas, line, &mut annotator)
                });
            }
            reuse.end_run(annotator);
        }
        if budget::spent().is_some() {
            return (Replacements::default(), 0);
        }
        let (replacements, run_penalty) = analyzer.analyze(&context, &mut style, &lines);
        if index + 1 < runs.len() {
            for line in &lines {
                line.release();
            }
        }
        if analyzer.is_done() {
            return (Replacements::default(), 0);
        }
        penalty = penalty.wrapping_add(run_penalty);
        for replacement in replacements {
            if result.add(replacement).is_err() {
                return (Replacements::default(), 0);
            }
        }
    }
    (result, penalty)
}
