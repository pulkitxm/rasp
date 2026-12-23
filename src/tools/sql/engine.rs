use std::collections::HashSet;

use sqruff_lib::core::config::FluffConfig;
use sqruff_lib::core::linter::common::{ParsedString, RenderedFile};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::rules::{ErasedRule, LintPhase, crawl};
use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::errors::{SQLBaseError, SQLParseError};
use sqruff_lib_core::helpers::ToMatchable;
use sqruff_lib_core::linter::compute_anchor_edit_info;
use sqruff_lib_core::parser::Parser;
use sqruff_lib_core::parser::context::ParseContext;
use sqruff_lib_core::parser::grammar::Nothing;
use sqruff_lib_core::parser::parsers::StringParser;
use sqruff_lib_core::parser::segments::{ErasedSegment, Tables};
use sqruff_lib_core::templaters::TemplatedFile;

use super::fixed::UNPARSABLE;

const PASSES_AFTER_MAIN: usize = 2;

pub(super) fn completed(mut dialect: Dialect) -> Dialect {
    loop {
        let missing: HashSet<_> = dialect
            .validation_errors()
            .iter()
            .map(|error| error.missing_reference().to_owned())
            .collect();
        if missing.is_empty() {
            return dialect;
        }
        dialect.add(missing.into_iter().map(|name| {
            let is_keyword = name
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_');
            let grammar = if is_keyword {
                StringParser::new(&name, SyntaxKind::Keyword).to_matchable()
            } else {
                Nothing::new().to_matchable()
            };
            (name.into(), grammar.into())
        }));
    }
}

pub(super) fn parse(
    linter: &Linter,
    dialect: &Dialect,
    tables: &Tables,
    path: String,
    rendered: RenderedFile,
) -> ParsedString {
    if !rendered.templater_violations.is_empty() || !rendered.alternate_templated_files.is_empty() {
        return linter.parse_rendered(tables, rendered);
    }
    let config = linter.config();
    let mut violations: Vec<SQLBaseError> = Vec::new();
    let mut tree = None;
    if rendered.templated_file.is_templated() {
        let (tokens, errors) =
            Linter::lex_templated_file(tables, rendered.templated_file.clone(), dialect);
        violations.extend(errors.into_iter().map(Into::into));
        if let Some(tokens) = tokens {
            match parser(config, dialect).parse(tables, &tokens) {
                Ok(parsed) => tree = parsed,
                Err(mut error) => {
                    if error.segment.is_none() {
                        error.segment = tokens.iter().find(|token| token.is_code()).cloned();
                    }
                    violations.push(error.into());
                }
            }
        }
    }
    if let Some(tree) = &tree {
        let unparsable = SyntaxSet::single(SyntaxKind::Unparsable);
        violations.extend(
            tree.recursive_crawl(&unparsable, true, &SyntaxSet::EMPTY, true)
                .into_iter()
                .map(|segment| {
                    SQLParseError {
                        description: UNPARSABLE.to_owned(),
                        segment: Some(segment),
                    }
                    .into()
                }),
        );
    }
    ParsedString {
        tree,
        violations,
        templated_file: rendered.templated_file,
        filename: path,
        source_str: rendered.source_str,
        newline_map: rendered.newline_map,
        config: config.clone(),
        alternate_variants: Vec::new(),
    }
}

pub(super) fn is_one_token(dialect: &Dialect, text: &str) -> bool {
    let file = TemplatedFile::from(text);
    let (tokens, errors) = Linter::lex_templated_file(&Tables::default(), file, dialect);
    errors.is_empty()
        && tokens.is_some_and(|tokens| {
            let mut code = tokens.iter().filter(|token| token.is_code());
            code.next().is_some_and(|token| token.raw() == text) && code.next().is_none()
        })
}

fn parser<'a>(config: &FluffConfig, dialect: &'a Dialect) -> Parser<'a> {
    let own: Parser<'_> = config.into();
    Parser::new_with_limits(
        dialect,
        own.indentation_config(),
        own.max_parse_depth(),
        own.max_parse_nodes(),
    )
}

pub(super) struct Fixer<'a> {
    pub(super) linter: &'a Linter,
    pub(super) dialect: &'a Dialect,
    pub(super) rules: &'a [ErasedRule],
    pub(super) no_grammar: &'a Dialect,
    pub(super) passes: usize,
}

impl Fixer<'_> {
    pub(super) fn fix(
        &self,
        tables: &Tables,
        mut tree: ErasedSegment,
        file: &TemplatedFile,
    ) -> ErasedSegment {
        let mut versions: HashSet<String> = HashSet::from([tree.raw().to_string()]);
        for phase in [LintPhase::Main, LintPhase::Post] {
            let passes = match phase {
                LintPhase::Main => self.passes,
                LintPhase::Post => PASSES_AFTER_MAIN,
            };
            for pass in 0..passes {
                let is_first = phase == LintPhase::Main && pass == 0;
                let mut changed = false;
                for rule in self.rules {
                    if !is_first && (rule.lint_phase() != phase || !rule.is_fix_compatible()) {
                        continue;
                    }
                    if let Some(fixed) = self.apply(rule, tables, &tree, file)
                        && versions.insert(fixed.raw().to_string())
                    {
                        tree = fixed;
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }
        }
        tree
    }

    fn apply(
        &self,
        rule: &ErasedRule,
        tables: &Tables,
        tree: &ErasedSegment,
        file: &TemplatedFile,
    ) -> Option<ErasedSegment> {
        let mut edits = hashbrown::HashMap::new();
        let config = self.linter.config();
        crawl(
            rule,
            tables,
            self.dialect,
            file,
            tree.clone(),
            config,
            &mut |result| compute_anchor_edit_info(&mut edits, result.fixes),
        )
        .ok()?;
        if edits.is_empty() {
            return None;
        }
        let accepting = Parser::from(self.no_grammar);
        let mut unchecked: ParseContext<'_> = (&accepting).into();
        let (fixed, ..) = tree.apply_fixes_with_options(&mut edits, &mut unchecked, false);
        (reads_the_same(tree, &fixed) || self.parses(tables, &fixed)).then_some(fixed)
    }

    fn parses(&self, tables: &Tables, tree: &ErasedSegment) -> bool {
        let file = TemplatedFile::from(tree.raw().as_str());
        let (tokens, errors) = Linter::lex_templated_file(tables, file, self.dialect);
        errors.is_empty()
            && tokens
                .and_then(|tokens| {
                    parser(self.linter.config(), self.dialect)
                        .parse(tables, &tokens)
                        .ok()?
                })
                .is_some_and(|tree| !tree.descendant_type_set().contains(SyntaxKind::Unparsable))
    }
}

fn reads_the_same(before: &ErasedSegment, after: &ErasedSegment) -> bool {
    let (before, after) = (spaced(before), spaced(after));
    before.len() == after.len()
        && before
            .iter()
            .zip(&after)
            .all(|((before, was_apart), (after, is_apart))| {
                was_apart == is_apart
                    && before.get_type() == after.get_type()
                    && before.raw().eq_ignore_ascii_case(after.raw())
            })
}

fn spaced(tree: &ErasedSegment) -> Vec<(ErasedSegment, bool)> {
    let mut code: Vec<(ErasedSegment, bool)> = Vec::new();
    let mut apart = true;
    for segment in tree.get_raw_segments() {
        if segment.is_code() {
            let always_apart =
                |segment: &ErasedSegment| [",", ";"].contains(&segment.raw().as_str());
            let is_apart = apart
                || always_apart(&segment)
                || code.last().is_some_and(|(last, _)| always_apart(last));
            code.push((segment, is_apart));
            apart = false;
        } else if !segment.raw().is_empty() {
            apart = true;
        }
    }
    code
}
