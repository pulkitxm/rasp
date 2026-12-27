/*! The order of the formatting passes and the pass that does the layout, ported from
`clang/lib/Format/Format.cpp` of LLVM 23.1.8.
Part of the LLVM Project, under the Apache License v2.0 with LLVM Exceptions.
Translated to Rust and changed for rasp. */

use crate::analyzer::{Analyzer, Context, Env, KeptLines, process};
use crate::annotator::TokenAnnotator;
use crate::budget::is_spent;
use crate::definition_separator::{DefinitionBlockSeparator, uses_crlf};
use crate::include_sorter::is_likely_xml;
use crate::indenter::ContinuationIndenter;
use crate::kinds::{Kind, LangOpts, TT};
use crate::line::Line;
use crate::line_formatter::{FormattingAttemptStatus, UnwrappedLineFormatter};
use crate::literal_fixers::{fix_integer_literal_separators, fix_numeric_literal_case};
use crate::macros::{Names, Source, may_quote};
use crate::namespace_comments::NamespaceEndCommentsFixer;
use crate::objc_property::ObjCPropertyAttributeOrderFixer;
use crate::presets::{
    expand_presets_brace_wrapping, expand_presets_space_before_parens,
    expand_presets_spaces_in_parens, llvm_style,
};
use crate::qualifier_alignment::{LeftRightQualifierAlignmentFixer, prepare_passes};
use crate::raw_lexer::RawLexer;
use crate::replacements::Replacements;
use crate::style::{
    EnumTrailingCommaStyle, FormatStyle, LanguageKind, LanguageStandard, PointerAlignmentStyle,
    QualifierAlignmentStyle, ReferenceAlignmentStyle, RemoveParenthesesStyle,
    RequiresClausePositionStyle, SeparateDefinitionStyle, SortUsingDeclarationsOptions,
};
use crate::token::{FormatToken, OptTok, PackingKind, TokenSet};
use crate::token_passes::{
    BracesInserter, BracesRemover, EnumTrailingCommaEditor, ObjCHeaderStyleGuesser, ParensRemover,
    SemiRemover,
};
use crate::using_sorter::{UsingDeclarationsSorter, sort_using_declarations};
use crate::whitespace::WhitespaceManager;
use typed_arena::Arena;

struct Words<'a> {
    code: &'a str,
    lexer: RawLexer<'a>,
}

impl<'a> Words<'a> {
    fn new(code: &'a str, lang: LangOpts) -> Self {
        Self {
            code,
            lexer: RawLexer::new(code, lang),
        }
    }
}

impl<'a> Iterator for Words<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let token = self.lexer.lex();
        if token.kind == Kind::Eof {
            return None;
        }
        let start = token.start as usize;
        self.code.get(start..start + token.len as usize)
    }
}

struct Formatter {
    bin_pack_inconclusive_functions: bool,
    status: FormattingAttemptStatus,
    needs_penalty: bool,
}

impl Formatter {
    const fn new(needs_penalty: bool) -> Self {
        Self {
            needs_penalty,
            bin_pack_inconclusive_functions: false,
            status: FormattingAttemptStatus {
                format_complete: true,
                line: 0,
                level_overflow: false,
            },
        }
    }

    fn derive_local_style(&mut self, style: &mut FormatStyle, lines: &[Line<'_>]) {
        let mut has_bin_packed_function = false;
        let mut has_one_per_line_function = false;
        for line in lines {
            let mut tok = line.first.nxt();
            while let Some(current) = tok
                && let Some(next) = current.nxt()
            {
                if current.is(PackingKind::BinPacked) {
                    has_bin_packed_function = true;
                }
                if current.is(PackingKind::OnePerLine) {
                    has_one_per_line_function = true;
                }
                tok = Some(next);
            }
        }
        if style.derive_pointer_alignment {
            let net_right_count = count_variable_alignments(lines);
            if net_right_count > 0 {
                style.pointer_alignment = PointerAlignmentStyle::Right;
            } else if net_right_count < 0 {
                style.pointer_alignment = PointerAlignmentStyle::Left;
            }
            style.reference_alignment = ReferenceAlignmentStyle::Pointer;
        }
        if style.standard == LanguageStandard::Auto {
            style.standard = if has_cpp03_incompatible_format(lines) {
                LanguageStandard::Latest
            } else {
                LanguageStandard::Cpp03
            };
        }
        self.bin_pack_inconclusive_functions =
            has_bin_packed_function || !has_one_per_line_function;
    }
}

impl Analyzer for Formatter {
    fn kept_lines(&self) -> KeptLines {
        if self.needs_penalty {
            KeptLines::None
        } else {
            KeptLines::Finished
        }
    }

    fn analyze<'a>(
        &mut self,
        context: &Context<'a, '_>,
        style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        let lang = LangOpts::new(style);
        self.derive_local_style(style, lines);
        let style: &FormatStyle = style;
        let mut annotator = TokenAnnotator::new(style);
        annotator.lang = lang;
        for &line in lines {
            if is_spent() {
                break;
            }
            annotator.calculate_formatting_information(line);
        }
        annotator.set_comment_line_levels(lines);

        let env = &context.env;
        let whitespaces = WhitespaceManager::new(env.code, style, uses_crlf(style, env.code));
        whitespaces.expect_changes(context.tokens.len());
        let indenter = ContinuationIndenter::new(
            context.arenas,
            style,
            env.code,
            &whitespaces,
            self.bin_pack_inconclusive_functions,
        );
        let mut formatter = UnwrappedLineFormatter::new(
            &indenter,
            &whitespaces,
            style,
            env.code,
            self.needs_penalty,
        );
        let penalty = formatter.format(
            lines,
            false,
            0,
            false,
            env.first_start_column,
            env.next_start_column,
            env.last_start_column,
        );
        let status = formatter.status();
        if !status.format_complete {
            let level_overflow = status.level_overflow || self.status.level_overflow;
            self.status = FormattingAttemptStatus {
                level_overflow,
                ..status
            };
        }
        (whitespaces.generate_replacements(), penalty)
    }
}

struct OnePass<'f> {
    fixes_namespaces: bool,
    sorts_using: bool,
    namespaces: NamespaceEndCommentsFixer,
    laid_out: TokenSet,
    formatter: &'f mut Formatter,
    has_fixes: bool,
}

impl Analyzer for OnePass<'_> {
    fn kept_lines(&self) -> KeptLines {
        self.formatter.kept_lines()
    }

    fn is_done(&self) -> bool {
        self.has_fixes
    }

    fn analyze<'a>(
        &mut self,
        context: &Context<'a, '_>,
        style: &mut FormatStyle,
        lines: &[Line<'a>],
    ) -> (Replacements, u32) {
        let code = context.env.code;
        self.has_fixes = self.fixes_namespaces
            && !self
                .namespaces
                .fixes(style, lines, &self.laid_out)
                .is_empty()
            || self.sorts_using
                && !sort_using_declarations(code, style, lines, &self.laid_out).is_empty();
        if self.has_fixes {
            return (Replacements::default(), 0);
        }
        for line in lines {
            if line.starts_with((Kind::RBrace,)) || line.starts_with((Kind::KwUsing,)) {
                self.laid_out.insert_open(line.first);
            }
        }
        self.formatter.analyze(context, style, lines)
    }
}

fn has_cpp03_incompatible_format(lines: &[Line<'_>]) -> bool {
    lines.iter().any(|line| {
        has_cpp03_incompatible_format(&line.children.borrow())
            || std::iter::successors(line.first.nxt(), |tok| tok.nxt()).any(|tok| {
                !tok.has_whitespace_before()
                    && ((tok.is(Kind::Coloncolon) && tok.prev().is(TT::TemplateOpener))
                        || (tok.is(TT::TemplateCloser) && tok.prev().is(TT::TemplateCloser)))
            })
    })
}

fn count_variable_alignments(lines: &[Line<'_>]) -> i32 {
    let mut alignment_diff = 0;
    for line in lines {
        alignment_diff += count_variable_alignments(&line.children.borrow());

        let mut tok = line.first_non_comment();
        while let Some(first) = tok {
            tok = first.nxt();
            if first.is_not(TT::PointerOrReference) {
                continue;
            }

            let preceded_by_name = first.prev().is_some_and(|prev| prev.has_ident.get());
            let space_before = first.has_whitespace_before();

            while let Some(next) = tok
                && next.is(TT::PointerOrReference)
            {
                tok = next.nxt();
            }

            let followed_by_name = tok.is_some_and(|next| next.has_ident.get());
            let space_after = tok.is_some_and(FormatToken::has_whitespace_before);

            if (!preceded_by_name && !followed_by_name)
                || (preceded_by_name && followed_by_name && space_before == space_after)
            {
                continue;
            }

            if (preceded_by_name && space_before) || (followed_by_name && !space_after) {
                alignment_diff += 1;
            } else if (preceded_by_name && !space_before) || (followed_by_name && space_after) {
                alignment_diff -= 1;
            }
        }
    }
    alignment_diff
}

struct Runner<'c> {
    env: Env<'c>,
    lang: LangOpts,
    changed_code: Option<String>,
    fixes: Replacements,
    penalty: u32,
}

fn outside_kept_places(code: &str, lang: LangOpts, fixes: Replacements) -> Replacements {
    let strings = Arena::new();
    let places = Source::read(code, lang, &strings).places_to_keep();
    if places.is_empty() {
        return fixes;
    }
    let mut kept = Replacements::default();
    for fix in fixes {
        let start = fix.offset as usize;
        let end = start + fix.length as usize;
        let at = places.partition_point(|place| place.start <= start);
        let is_kept = at
            .checked_sub(1)
            .and_then(|at| places.get(at))
            .is_some_and(|place| end <= place.end);
        if !is_kept && kept.add(fix).is_err() {
            return Replacements::default();
        }
    }
    kept
}

impl Runner<'_> {
    fn run(&mut self, pass: impl FnOnce(&Env<'_>) -> (Replacements, u32)) {
        let env = self.current_env();
        let (mut fixes, penalty) = pass(&env);
        if !fixes.is_empty() && may_quote(env.code) {
            fixes = outside_kept_places(env.code, self.lang, fixes);
        }
        if fixes.is_empty() {
            self.penalty = self.penalty.wrapping_add(penalty);
        } else if let Some(code) = fixes.apply(env.code) {
            self.changed_code = Some(code);
            self.accept(fixes, penalty);
        }
    }

    fn run_last(&mut self, pass: impl FnOnce(&Env<'_>) -> (Replacements, u32)) {
        let env = self.current_env();
        let (fixes, penalty) = pass(&env);
        if fixes.is_applicable(env.code) {
            self.accept(fixes, penalty);
        }
    }

    fn current_env(&self) -> Env<'_> {
        Env {
            code: self.changed_code.as_deref().unwrap_or(self.env.code),
            ..self.env
        }
    }

    fn holds(&self, word: &str, times: usize) -> bool {
        let code = self.current_env().code;
        splits_a_word(code)
            || code.matches(word).nth(times - 1).is_some()
                && Words::new(code, self.lang)
                    .filter(|found| *found == word)
                    .nth(times - 1)
                    .is_some()
    }

    fn accept(&mut self, fixes: Replacements, penalty: u32) {
        self.penalty = self.penalty.wrapping_add(penalty);
        if self.fixes.is_empty() {
            self.fixes = fixes;
        } else {
            self.fixes = self.fixes.merge(&fixes);
        }
    }
}

pub fn splits_a_word(code: &str) -> bool {
    let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let mut parts = code.split('\\');
    let mut before = parts.next().unwrap_or("");
    parts.any(|after| {
        let is_split = before.bytes().next_back().is_some_and(is_word)
            && after.starts_with(|c: char| c.is_ascii_whitespace())
            && after
                .bytes()
                .find(|byte| !byte.is_ascii_whitespace())
                .is_some_and(is_word);
        before = after;
        is_split
    })
}

pub fn internal_reformat(
    style: &FormatStyle,
    code: &str,
    first_start_column: u32,
    next_start_column: u32,
    last_start_column: u32,
    file_name: &str,
    status: Option<&mut FormattingAttemptStatus>,
) -> (Replacements, u32) {
    if style.disable_format || is_likely_xml(code) {
        return (Replacements::default(), 0);
    }

    let mut expanded = style.clone();
    expand_presets_brace_wrapping(&mut expanded);
    expand_presets_space_before_parens(&mut expanded);
    expand_presets_spaces_in_parens(&mut expanded);

    expanded.insert_braces = false;
    expanded.remove_braces_llvm = false;
    expanded.remove_parentheses = RemoveParenthesesStyle::Leave;
    expanded.remove_semicolon = false;

    if matches!(
        expanded.requires_clause_position,
        RequiresClausePositionStyle::SingleLine | RequiresClausePositionStyle::WithPreceding
    ) {
        expanded.indent_requires_clause = false;
    }
    if expanded.brace_wrapping.after_enum {
        expanded.allow_short_enums_on_a_single_line = false;
    }

    let mut runner = Runner {
        env: Env {
            code,
            file_name,
            first_start_column,
            next_start_column,
            last_start_column,
        },
        lang: LangOpts::new(&expanded),
        changed_code: None,
        fixes: Replacements::default(),
        penalty: 0,
    };

    runner.run(|env| (fix_integer_literal_separators(env, &expanded), 0));
    runner.run(|env| (fix_numeric_literal_case(env, &expanded), 0));

    if style.is_cpp() {
        run_cpp_passes(style, &expanded, &mut runner);
    }
    let fixes_namespaces = style.is_cpp() && may_fix_namespaces(style, &runner);
    let sorts_using = style.is_cpp() && may_sort_using(style, &runner);
    let separates_definitions = style.separate_definition_blocks != SeparateDefinitionStyle::Leave;
    let orders_attributes =
        style.language == LanguageKind::ObjC && !style.objc_property_attribute_order.is_empty();

    let mut formatter = Formatter::new(status.is_none());
    let mut pass = OnePass {
        fixes_namespaces,
        sorts_using,
        namespaces: NamespaceEndCommentsFixer::default(),
        laid_out: TokenSet::default(),
        formatter: &mut formatter,
        has_fixes: separates_definitions || orders_attributes,
    };
    let laid_out = if pass.has_fixes {
        (Replacements::default(), 0)
    } else {
        process(&runner.current_env(), &expanded, false, &mut pass)
    };
    if pass.has_fixes {
        if fixes_namespaces {
            let mut fixer = NamespaceEndCommentsFixer::default();
            runner.run(|env| process(env, &expanded, false, &mut fixer));
        }
        if sorts_using {
            runner.run(|env| process(env, &expanded, false, &mut UsingDeclarationsSorter));
        }
        if separates_definitions {
            runner.run(|env| process(env, &expanded, false, &mut DefinitionBlockSeparator));
        }
        if orders_attributes {
            let mut fixer = ObjCPropertyAttributeOrderFixer::new(&expanded);
            runner.run(|env| process(env, &expanded, false, &mut fixer));
        }
        formatter = Formatter::new(status.is_none());
        runner.run_last(|env| process(env, &expanded, false, &mut formatter));
    } else {
        runner.run_last(|_| laid_out);
    }
    if let Some(status) = status
        && !formatter.status.format_complete
    {
        *status = formatter.status;
    }

    let mut fixes = runner.fixes;
    if style.qualifier_alignment != QualifierAlignmentStyle::Leave {
        let mut effective = Replacements::default();
        for fix in fixes {
            let start = fix.offset as usize;
            if code.get(start..start + fix.length as usize) != Some(fix.text.as_str()) {
                let _ = effective.add(fix);
            }
        }
        fixes = effective;
    }
    (fixes, runner.penalty)
}

fn run_cpp_passes(style: &FormatStyle, expanded: &FormatStyle, runner: &mut Runner<'_>) {
    let strings = Arena::new();
    let names = if style.qualifier_alignment != QualifierAlignmentStyle::Leave
        || style.enum_trailing_comma != EnumTrailingCommaStyle::Leave
        || style.remove_semicolon
    {
        Source::read(runner.env.code, runner.lang, &strings).names()
    } else {
        Names::default()
    };

    if style.qualifier_alignment != QualifierAlignmentStyle::Leave {
        let passes = prepare_passes(&expanded.qualifier_order);
        let left = passes.left.iter().map(|&qualifier| (qualifier, false));
        let right = passes.right.iter().map(|&qualifier| (qualifier, true));
        for (qualifier, right_align) in left.chain(right) {
            runner.run(|env| {
                let mut fixer = LeftRightQualifierAlignmentFixer::new(
                    expanded,
                    qualifier,
                    &passes.configured,
                    right_align,
                    &names,
                );
                process(env, expanded, false, &mut fixer)
            });
        }
    }

    if style.remove_parentheses != RemoveParenthesesStyle::Leave {
        let mut style_with_removal = expanded.clone();
        style_with_removal.remove_parentheses = style.remove_parentheses;
        runner.run(|env| process(env, &style_with_removal, true, &mut ParensRemover));
    }

    if style.insert_braces {
        let mut style_with_insertion = expanded.clone();
        style_with_insertion.insert_braces = true;
        runner.run(|env| process(env, &style_with_insertion, true, &mut BracesInserter));
    }

    if style.remove_braces_llvm {
        let mut style_with_removal = expanded.clone();
        style_with_removal.remove_braces_llvm = true;
        runner.run(|env| process(env, &style_with_removal, true, &mut BracesRemover));
    }

    if style.remove_semicolon {
        let mut style_with_removal = expanded.clone();
        style_with_removal.remove_semicolon = true;
        runner.run(|env| {
            process(
                env,
                &style_with_removal,
                false,
                &mut SemiRemover { names: &names },
            )
        });
    }

    if style.enum_trailing_comma != EnumTrailingCommaStyle::Leave {
        runner.run(|env| {
            process(
                env,
                expanded,
                true,
                &mut EnumTrailingCommaEditor { names: &names },
            )
        });
    }
}

fn may_fix_namespaces(style: &FormatStyle, runner: &Runner<'_>) -> bool {
    style.fix_namespace_comments
        && (runner.holds("namespace", 1)
            || expands_to(style, "namespace")
            || style
                .namespace_macros
                .iter()
                .any(|name| runner.holds(name, 1) || expands_to(style, name)))
}

fn may_sort_using(style: &FormatStyle, runner: &Runner<'_>) -> bool {
    style.sort_using_declarations != SortUsingDeclarationsOptions::Never
        && (runner.holds("using", 2) || expands_to(style, "using"))
}

fn expands_to(style: &FormatStyle, word: &str) -> bool {
    style.macros.iter().any(|text| text.contains(word))
}

pub fn is_likely_objc_header(code: &str, file_name: &str) -> bool {
    let file_name = if file_name.is_empty() {
        "guess.h"
    } else {
        file_name
    };
    let mut guesser = ObjCHeaderStyleGuesser::default();
    process(
        &Env::new(code, file_name),
        &llvm_style(LanguageKind::Cpp),
        false,
        &mut guesser,
    );
    guesser.is_objc
}
