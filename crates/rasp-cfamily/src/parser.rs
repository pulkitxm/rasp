/*! The unwrapped line parser, ported from `clang/lib/Format/UnwrappedLineParser.cpp` of LLVM
23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

mod blocks;
mod directives;
mod expressions;
mod objc;
mod records;
mod requires;
mod statements;
mod structural;
mod tokens;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::mem;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::budget;
use crate::kinds::{Kind, LangOpts};
use crate::line::{RunLine, SharedLines, UnwrappedLine};
use crate::macro_expander::MacroExpander;
use crate::macro_reconstructor::{MacroCallReconstructor, Unexpanded, token_key};
use crate::macros::Statements;
use crate::posix_regex::PosixRegex;
use crate::style::{BraceWrappingAfterControlStatementStyle, FormatStyle, PPDirectiveIndentStyle};
use crate::token::{Arenas, FormatToken, Tok};
use crate::token_source::TokenSource;
use tokens::CommentColumn;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IfStmtKind {
    NotIf,
    IfOnly,
    IfElse,
    IfElseIf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Lines,
    PreprocessorDirectives,
    Children,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BranchKind {
    Conditional,
    Unreachable,
}

#[derive(Debug, Clone, Copy)]
struct Branch {
    kind: BranchKind,
    line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IncludeGuardState {
    Inited,
    IfNdefed,
    Defined,
    Found,
    Rejected,
}

struct LineState<'a> {
    pre_block_line: UnwrappedLine<'a>,
    original_target: Target,
    outer_children: Option<Vec<UnwrappedLine<'a>>>,
}

pub struct UnwrappedLineParser<'a, 's> {
    arenas: &'a Arenas<'a>,
    style: &'s FormatStyle,
    is_cpp: bool,
    lang: LangOpts,
    comment_pragmas: PosixRegex,
    line: UnwrappedLine<'a>,
    current_expanded_lines: Vec<UnwrappedLine<'a>>,
    expanded_lines: FxHashMap<usize, Vec<UnwrappedLine<'a>>>,
    unexpanded: Unexpanded<'a>,
    in_expansion: bool,
    reconstruct: Option<MacroCallReconstructor<'a>>,
    comments_before_next_token: Vec<Tok<'a>>,
    format_tok: Tok<'a>,
    at_end_of_pp_line: bool,
    lines: Vec<UnwrappedLine<'a>>,
    preprocessor_directives: Vec<UnwrappedLine<'a>>,
    children: Vec<UnwrappedLine<'a>>,
    target: Target,
    declaration_scopes: Vec<bool>,
    tokens: TokenSource<'a>,
    statements: Statements,
    defined_macros: FxHashSet<&'a str>,
    all_tokens: Vec<Tok<'a>>,
    nested_too_deep: Vec<bool>,
    nested_lambdas: Vec<bool>,
    is_in_a_declaration: bool,
    is_in_a_call: bool,
    is_in_a_macro_call: bool,
    swallowed_semicolons: u32,
    quoted_macros: Vec<usize>,
    saw_a_comma: bool,
    is_decltype_auto_function: bool,
    pp_stack: Vec<Branch>,
    pp_branch_level: i32,
    pp_level_branch_index: Vec<i32>,
    pp_level_branch_count: Vec<i32>,
    branch_places: Option<BranchPlaces>,
    pp_chain_branch_index: Vec<i32>,
    include_guard: IncludeGuardState,
    include_guard_token: Option<Tok<'a>>,
    first_start_column: u32,
    macros: MacroExpander<'a>,
    macro_work: usize,
    has_repeated_tokens: bool,
    comment_column: Cell<Option<CommentColumn<'a>>>,
}

const fn include_guard_state(style: PPDirectiveIndentStyle) -> IncludeGuardState {
    match style {
        PPDirectiveIndentStyle::None | PPDirectiveIndentStyle::Leave => IncludeGuardState::Rejected,
        PPDirectiveIndentStyle::AfterHash | PPDirectiveIndentStyle::BeforeHash => {
            IncludeGuardState::Inited
        }
    }
}

const MOST_TOKENS_OF_EVERY_RUN: usize = 2_000_000;

#[derive(Debug, Default)]
struct BranchPlaces {
    first_branches: usize,
    others: BTreeSet<Vec<i32>>,
}

impl BranchPlaces {
    fn note(&mut self, place: &[i32]) {
        if place.iter().any(|index| *index < 0) {
            return;
        }
        if place.iter().all(|index| *index == 0) {
            self.first_branches = self.first_branches.max(place.len());
        } else if budget::spent().is_none() && self.others.insert(place.to_vec()) {
            budget::reserve(size_of_val(place));
        }
    }

    fn later_runs(&self, counts: &[i32]) -> Vec<Vec<i32>> {
        let reached: Vec<&[i32]> = self
            .others
            .iter()
            .map(Vec::as_slice)
            .filter(|place| {
                let is_reached = |(index, count): (&i32, &i32)| *index == 0 || index < count;
                place.iter().zip(counts).all(is_reached)
            })
            .collect();
        let mut branches: FxHashMap<&[i32], i32> = FxHashMap::default();
        for place in &reached {
            if let Some((index, parent)) = place.split_last() {
                let known = branches.entry(parent).or_default();
                *known = (*known).max(index + 1);
            }
        }
        let zeros = vec![0; self.first_branches];
        let first_branches = (0..=zeros.len())
            .filter(|depth| *depth == zeros.len() || counts.get(*depth) > Some(&1))
            .filter_map(|depth| zeros.get(..depth))
            .map(|place| (place, i32::from(place.len() < zeros.len())));
        let mut runs: Vec<Vec<i32>> = first_branches
            .chain(reached.iter().map(|place| (*place, 0)))
            .filter_map(|(place, least)| {
                let Some(count) = counts.get(place.len()) else {
                    return Some(place.to_vec());
                };
                let hidden = branches.get(place).copied().unwrap_or(0).max(least);
                (hidden < (*count).max(1)).then(|| [place, &[hidden]].concat())
            })
            .filter(|run| run.iter().any(|index| *index > 0))
            .collect();
        runs.sort_unstable();
        runs
    }
}

impl<'a, 's> UnwrappedLineParser<'a, 's> {
    pub fn new(
        arenas: &'a Arenas<'a>,
        style: &'s FormatStyle,
        first_start_column: u32,
        tokens: Vec<Tok<'a>>,
    ) -> Self {
        let first_macro_offset = tokens
            .last()
            .map_or(0, |last| last.end_loc().max(last.ws_end.get()))
            .saturating_add(2);
        Self {
            arenas,
            style,
            is_cpp: style.is_cpp(),
            lang: LangOpts::new(style),
            comment_pragmas: PosixRegex::cached(&style.comment_pragmas, false),
            line: UnwrappedLine::default(),
            current_expanded_lines: Vec::new(),
            expanded_lines: FxHashMap::default(),
            unexpanded: FxHashMap::default(),
            in_expansion: false,
            reconstruct: None,
            comments_before_next_token: Vec::new(),
            format_tok: arenas.new_token(),
            at_end_of_pp_line: false,
            lines: Vec::new(),
            preprocessor_directives: Vec::new(),
            children: Vec::new(),
            target: Target::Lines,
            declaration_scopes: Vec::new(),
            statements: Statements::default(),
            defined_macros: FxHashSet::default(),
            is_in_a_macro_call: false,
            swallowed_semicolons: 0,
            quoted_macros: Vec::new(),
            tokens: TokenSource::new(arenas, tokens.clone()),
            all_tokens: tokens,
            nested_too_deep: Vec::new(),
            nested_lambdas: Vec::new(),
            is_in_a_declaration: false,
            is_in_a_call: false,
            saw_a_comma: false,
            is_decltype_auto_function: false,
            pp_stack: Vec::new(),
            pp_branch_level: -1,
            pp_level_branch_index: Vec::new(),
            pp_level_branch_count: Vec::new(),
            branch_places: Some(BranchPlaces::default()),
            pp_chain_branch_index: Vec::new(),
            include_guard: include_guard_state(style.indent_pp_directives),
            include_guard_token: None,
            first_start_column,
            macros: MacroExpander::new(arenas, style, first_macro_offset),
            macro_work: 0,
            has_repeated_tokens: false,
            comment_column: Cell::new(None),
        }
    }

    #[must_use]
    pub fn with_statements(mut self, statements: Statements) -> Self {
        self.statements = statements;
        self
    }

    #[must_use]
    pub fn with_defined_macros(mut self, names: FxHashSet<&'a str>, quoted: &[usize]) -> Self {
        self.defined_macros = names;
        self.quoted_macros = (0..)
            .zip(&self.all_tokens)
            .filter(|(_, tok)| quoted.binary_search(&(tok.loc.get() as usize)).is_ok())
            .map(|(at, _)| at)
            .collect();
        self
    }

    fn reset(&mut self) {
        self.pp_branch_level = -1;
        self.include_guard = include_guard_state(self.style.indent_pp_directives);
        self.include_guard_token = None;
        self.line = UnwrappedLine {
            first_start_column: self.first_start_column,
            ..UnwrappedLine::default()
        };
        self.comments_before_next_token.clear();
        self.at_end_of_pp_line = false;
        self.is_decltype_auto_function = false;
        self.preprocessor_directives.clear();
        self.children.clear();
        self.target = Target::Lines;
        self.declaration_scopes.clear();
        self.nested_too_deep.clear();
        self.nested_lambdas.clear();
        self.is_in_a_declaration = false;
        self.is_in_a_call = false;
        self.saw_a_comma = false;
        self.pp_stack.clear();
        if !self.unexpanded.is_empty() {
            for tok in &self.all_tokens {
                *tok.macro_ctx.borrow_mut() = None;
            }
        }
        self.current_expanded_lines.clear();
        self.expanded_lines.clear();
        self.unexpanded.clear();
        self.in_expansion = false;
        self.reconstruct = None;
        self.macro_work = 0;
        self.has_repeated_tokens = false;
        self.comment_column.set(None);
        self.tokens.reset();
    }

    pub fn parse(mut self) -> Vec<Vec<RunLine<'a>>> {
        let mut shared = SharedLines::default();
        let mut runs = Vec::new();
        let mut waiting = None;
        loop {
            self.reset();
            self.read_token(0);
            self.parse_file();

            if self.include_guard == IncludeGuardState::Found {
                for line in &mut self.lines {
                    if line.in_pp_directive && line.level > 0 {
                        line.level -= 1;
                    }
                }
            }

            self.push_token(self.format_tok);
            self.add_unwrapped_line();

            let lines = mem::take(&mut self.lines);
            if !self.expanded_lines.is_empty() {
                runs.push(shared.share(self.expanded_run(&lines)));
            }
            runs.push(shared.share(lines));

            if let Some(places) = self.branch_places.take()
                && self.tokens_of_every_run() > MOST_TOKENS_OF_EVERY_RUN
            {
                waiting = Some(places.later_runs(&self.pp_level_branch_count).into_iter());
            }
            let next = match &mut waiting {
                Some(waiting) => waiting.next(),
                None => self.next_combination(),
            };
            let Some(mut indexes) = next else {
                return runs;
            };
            indexes.resize(self.pp_level_branch_count.len(), 0);
            self.pp_level_branch_index = indexes;
        }
    }

    fn tokens_of_every_run(&self) -> usize {
        self.pp_level_branch_count
            .iter()
            .filter_map(|count| usize::try_from(*count).ok())
            .fold(self.all_tokens.len(), |tokens, count| {
                tokens.saturating_mul(count.max(1))
            })
    }

    fn next_combination(&mut self) -> Option<Vec<i32>> {
        let mut indexes = mem::take(&mut self.pp_level_branch_index);
        while let (Some(index), Some(count)) = (indexes.pop(), self.pp_level_branch_count.last()) {
            if index + 1 < *count {
                indexes.push(index + 1);
                return Some(indexes);
            }
            _ = self.pp_level_branch_count.pop();
        }
        None
    }

    fn expanded_run(&self, lines: &[UnwrappedLine<'a>]) -> Vec<UnwrappedLine<'a>> {
        let mut run = Vec::with_capacity(lines.len());
        for line in lines {
            let expanded = line
                .tokens
                .first()
                .and_then(|first| self.expanded_lines.get(&token_key(first.tok)));
            match expanded {
                Some(expanded) => run.extend_from_slice(expanded),
                None => run.push(line.clone()),
            }
        }
        run
    }

    fn parse_file(&mut self) {
        let must_be_declaration = !self.line.in_pp_directive;
        self.enter_declaration_scope(must_be_declaration);
        if self.style.is_text_proto() {
            self.parse_braced_list(false, false);
        } else {
            self.parse_level(None, None, None);
        }
        if self.style.is_text_proto() && !self.comments_before_next_token.is_empty() {
            self.add_unwrapped_line();
        }
        self.flush_comments(true);
        self.add_unwrapped_line();
        self.leave_declaration_scope();
    }

    fn eof(&self) -> bool {
        self.format_tok.is(Kind::Eof)
    }

    const fn parsing_pp_directive(&self) -> bool {
        !matches!(self.target, Target::Lines)
    }

    const fn current_lines(&self) -> &Vec<UnwrappedLine<'a>> {
        match self.target {
            Target::Lines => &self.lines,
            Target::PreprocessorDirectives => &self.preprocessor_directives,
            Target::Children => &self.children,
        }
    }

    const fn current_lines_mut(&mut self) -> &mut Vec<UnwrappedLine<'a>> {
        match self.target {
            Target::Lines => &mut self.lines,
            Target::PreprocessorDirectives => &mut self.preprocessor_directives,
            Target::Children => &mut self.children,
        }
    }

    fn enter_declaration_scope(&mut self, must_be_declaration: bool) {
        self.line.must_be_declaration = must_be_declaration;
        self.declaration_scopes.push(must_be_declaration);
    }

    fn leave_declaration_scope(&mut self) {
        self.declaration_scopes.pop();
        self.line.must_be_declaration = self.declaration_scopes.last().copied().unwrap_or(true);
    }

    fn enter_line_state(&mut self, switch_to_preprocessor_lines: bool) -> LineState<'a> {
        let original_target = self.target;
        let mut outer_children = None;
        if switch_to_preprocessor_lines {
            self.target = Target::PreprocessorDirectives;
        } else if let Some(last) = self.line.tokens.last_mut() {
            self.target = Target::Children;
            let children = mem::take(&mut last.children);
            outer_children = Some(mem::replace(&mut self.children, children));
        }
        let line = UnwrappedLine {
            level: self.line.level,
            pp_level: self.line.pp_level,
            in_pp_directive: self.line.in_pp_directive,
            in_macro_body: self.line.in_macro_body,
            unbraced_body_level: self.line.unbraced_body_level,
            ..UnwrappedLine::default()
        };
        LineState {
            pre_block_line: mem::replace(&mut self.line, line),
            original_target,
            outer_children,
        }
    }

    fn leave_line_state(&mut self, state: LineState<'a>) {
        if !self.line.tokens.is_empty() {
            self.add_unwrapped_line();
        }
        self.line = state.pre_block_line;
        if self.target == Target::PreprocessorDirectives {
            self.at_end_of_pp_line = true;
        }
        if let Some(outer_children) = state.outer_children {
            let children = mem::replace(&mut self.children, outer_children);
            if let Some(last) = self.line.tokens.last_mut() {
                last.children = children;
            }
        }
        self.target = state.original_target;
    }

    fn enter_compound_statement(&mut self) -> u32 {
        self.enter_braces(
            self.style.brace_wrapping.after_control_statement
                == BraceWrappingAfterControlStatementStyle::Always,
            self.style.brace_wrapping.indent_braces,
        )
    }

    fn enter_braces(&mut self, wrap_brace: bool, indent_brace: bool) -> u32 {
        let old_level = self.line.level;
        if wrap_brace {
            self.add_unwrapped_line();
        }
        if indent_brace {
            self.increase_level();
        }
        old_level
    }

    const fn increase_level(&mut self) {
        self.line.level = self.line.level.wrapping_add(1);
    }

    const fn decrease_level(&mut self) {
        self.line.level = self.line.level.wrapping_sub(1);
    }
}

fn has_lowercase(tok: &FormatToken<'_>) -> bool {
    tok.text.get().bytes().any(|byte| byte.is_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::BranchPlaces;

    fn runs(places: &[&[i32]], counts: &[i32]) -> Vec<Vec<i32>> {
        let mut found = BranchPlaces::default();
        for place in places {
            found.note(place);
        }
        let mut runs = found.later_runs(counts);
        for run in &mut runs {
            run.resize(counts.len(), 0);
        }
        runs
    }

    fn all_runs(places: &[&[i32]], counts: &[i32]) -> Vec<Vec<i32>> {
        let mut seen: BTreeSet<Vec<&[i32]>> = BTreeSet::new();
        let mut run = vec![0; counts.len()];
        let mut runs = Vec::new();
        loop {
            let shown = places.iter().copied().filter(|p| run.starts_with(p));
            if seen.insert(shown.collect()) {
                runs.push(run.clone());
            }
            let Some(level) = (0..run.len()).rfind(|at| run[*at] + 1 < counts[*at]) else {
                break;
            };
            run[level] += 1;
            run[level + 1..].fill(0);
        }
        runs.split_off(1)
    }

    #[test]
    fn a_run_is_left_out_only_when_an_earlier_one_shows_the_same_branches() {
        type Case<'a> = (&'a [&'a [i32]], &'a [i32]);
        let cases: [Case<'_>; 7] = [
            (
                &[&[0], &[1], &[2], &[0, 0], &[0, 1], &[2, 0], &[2, 0, 0]],
                &[3, 2, 1],
            ),
            (&[&[0], &[1], &[1, 0], &[1, 1], &[0, 0]], &[2, 2]),
            (&[&[0], &[0, 0], &[0, 0, 0], &[0, 0, 1]], &[1, 1, 2]),
            (&[&[0], &[1], &[0, 1]], &[0, 2]),
            (
                &[&[0], &[0, 0], &[1], &[1, 0], &[1, 0, 0], &[1, 0, 1]],
                &[2, 3, 2],
            ),
            (&[&[1], &[1, -1], &[1, 0]], &[2, 1]),
            (&[&[]], &[]),
        ];
        for (places, counts) in cases {
            let places: Vec<&[i32]> = places
                .iter()
                .copied()
                .filter(|place| place.iter().all(|index| *index >= 0))
                .collect();
            assert_eq!(
                runs(&places, counts),
                all_runs(&places, counts),
                "{places:?} {counts:?}"
            );
        }
    }
}
