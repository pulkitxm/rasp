/*! The driver shared by all passes, ported from `clang/lib/Format/TokenAnalyzer.cpp` of
LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::annotator::TokenAnnotator;
use crate::budget::{self, is_spent};
use crate::lexer::FormatTokenLexer;
use crate::line::{AnnotatedLine, Line};
use crate::parser::UnwrappedLineParser;
use crate::replacements::Replacements;
use crate::style::FormatStyle;
use crate::token::{Arenas, Tok};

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

pub trait Analyzer {
    fn analyze<'a>(
        &mut self,
        context: &Context<'a, '_>,
        style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32);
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

fn process_in<'a>(
    arenas: &'a Arenas<'a>,
    env: &Env<'a>,
    style: &FormatStyle,
    skip_annotation: bool,
    analyzer: &mut impl Analyzer,
) -> (Replacements, u32) {
    let mut style = style.clone();
    let tokens = FormatTokenLexer::new(arenas, env.code, env.first_start_column, &style).lex();
    let runs =
        UnwrappedLineParser::new(arenas, &style, env.first_start_column, tokens.clone()).parse();
    let mut result = Replacements::default();
    let mut penalty = 0;
    let context = Context {
        arenas,
        env: *env,
        tokens: &tokens,
    };
    for run in &runs {
        let mut lines = Vec::with_capacity(run.len());
        {
            let mut annotator = TokenAnnotator::new(&style);
            for line in run {
                if is_spent() {
                    return (Replacements::default(), 0);
                }
                let line = AnnotatedLine::new(arenas, line);
                if !skip_annotation {
                    annotator.annotate(line);
                }
                lines.push(line);
            }
        }
        if budget::spent().is_some() {
            return (Replacements::default(), 0);
        }
        let (replacements, run_penalty) = analyzer.analyze(&context, &mut style, &lines);
        for line in &lines {
            line.release();
        }
        penalty += run_penalty;
        for replacement in replacements {
            if result.add(replacement).is_err() {
                return (Replacements::default(), 0);
            }
        }
    }
    (result, penalty)
}
