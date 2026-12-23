use std::collections::HashSet;
use std::ops::Range;

use anyhow::{Result, anyhow};
use sqruff_lib::core::config::FluffConfig;
use sqruff_lib::core::linter::common::{ParsedString, RenderedFile};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::rules::noqa::IgnoreMask;
use sqruff_lib::core::rules::{ErasedRule, LintPhase, crawl};
use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::errors::{SQLBaseError, SQLParseError};
use sqruff_lib_core::helpers::ToMatchable;
use sqruff_lib_core::lint_fix::LintFix;
use sqruff_lib_core::linter::compute_anchor_edit_info;
use sqruff_lib_core::parser::Parser;
use sqruff_lib_core::parser::context::ParseContext;
use sqruff_lib_core::parser::grammar::sequence::Sequence;
use sqruff_lib_core::parser::grammar::{Nothing, Ref};
use sqruff_lib_core::parser::parsers::{RegexParser, StringParser};
use sqruff_lib_core::parser::segments::{ErasedSegment, Tables};
use sqruff_lib_core::templaters::TemplatedFile;

use super::fixed::UNPARSABLE;
use super::rules::{explains_its_changes, has_a_place};
use super::trail::{Fixes, Round, Trail};

const PASSES_AFTER_MAIN: usize = 2;
const ONLY_EMPTY_LINES: &[&str] = &["LT12", "LT13", "LT15"];
const ALWAYS_APART: &[&str] = &[",", ";", "(", ")", "=", "<", ">", "<=", ">=", "<>", "!="];

pub(super) fn completed(mut dialect: Dialect) -> Dialect {
    if dialect.name() == DialectKind::Snowflake {
        let code = Sequence::new(vec![
            Ref::new("NegativeSegment").to_matchable(),
            Ref::new("ExceptionNumberSegment").to_matchable(),
        ]);
        let number = RegexParser::new("20[0-9]{3}", SyntaxKind::ExceptionCode);
        dialect.add([
            ("ExceptionCodeSegment".into(), code.to_matchable().into()),
            (
                "ExceptionNumberSegment".into(),
                number.to_matchable().into(),
            ),
        ]);
    }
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
        if let Some(escape) = tokens.as_deref().and_then(wrong_escape) {
            violations.push(
                SQLParseError {
                    description: UNPARSABLE.to_owned(),
                    segment: Some(escape),
                }
                .into(),
            );
        } else if let Some(tokens) = tokens {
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

fn wrong_escape(tokens: &[ErasedSegment]) -> Option<ErasedSegment> {
    let code: Vec<_> = tokens.iter().filter(|token| token.is_code()).collect();
    let is_character = |text: &str| {
        let mut letters = text.chars();
        letters.next() == Some('\'')
            && letters.next().is_some_and(|letter| {
                !(letter.is_ascii_hexdigit() || letter.is_whitespace() || "'+-)".contains(letter))
            })
            && letters.as_str() == "'"
    };
    code.windows(3).find_map(|parts| match parts {
        [text, word, escape]
            if text
                .raw()
                .get(..3)
                .is_some_and(|start| start.eq_ignore_ascii_case("u&'"))
                && word.raw().eq_ignore_ascii_case("uescape")
                && !is_character(escape.raw()) =>
        {
            Some((*escape).clone())
        }
        _ => None,
    })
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

fn has_noqa(text: &str) -> bool {
    memchr::memmem::find(text.as_bytes(), b"noqa").is_some()
}

fn lines_with_noqa(text: &str) -> Vec<Range<usize>> {
    if !has_noqa(text) {
        return Vec::new();
    }
    let mut start = 0;
    let mut lines = Vec::new();
    for line in text.split_inclusive('\n') {
        let end = start + line.len();
        if has_noqa(line) {
            lines.push(start..start + line.trim_end_matches(['\r', '\n']).len());
        }
        start = end;
    }
    lines
}

fn splits_or_joins(fix: &LintFix, lines: &[Range<usize>]) -> bool {
    let count = |parts: &[ErasedSegment]| -> usize {
        parts
            .iter()
            .map(|part| part.raw().matches('\n').count())
            .sum()
    };
    let changes_lines = match fix {
        LintFix::Delete { anchor } => anchor.raw().contains('\n'),
        LintFix::Replace { anchor, edit, .. } => count(std::slice::from_ref(anchor)) != count(edit),
        LintFix::CreateBefore { edit, .. } | LintFix::CreateAfter { edit, .. } => count(edit) > 0,
    };
    changes_lines
        && fix.anchor().get_position_marker().is_none_or(|marker| {
            let place = &marker.source_slice;
            lines
                .iter()
                .any(|line| place.start <= line.end && line.start <= place.end)
        })
}

fn mask(linter: &Linter, tree: &ErasedSegment, text: &str) -> Result<Option<IgnoreMask>> {
    if !has_noqa(text) {
        return Ok(None);
    }
    let core = |key: &str| linter.config().get(key, "core");
    let except = core("disable_noqa_except")
        .as_string()
        .filter(|value| !value.is_empty());
    if core("disable_noqa").as_bool().unwrap_or(false) && except.is_none() {
        return Ok(None);
    }
    let rules = linter
        .get_rulepack()
        .map_err(|error| anyhow!("{}", error.value))?;
    let rules = Linter::allowed_rule_ref_map(rules.reference_map(), except);
    Ok(Some(IgnoreMask::from_tree(tree, &rules).0))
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
    pub(super) reads_again: bool,
    pub(super) passes: usize,
}

struct Version {
    tree: ErasedSegment,
    file: TemplatedFile,
    mask: Option<IgnoreMask>,
    whole_lines: Vec<Range<usize>>,
}

struct Applied {
    tree: ErasedSegment,
    keeps_places: bool,
    fixes: Option<Fixes>,
}

impl Version {
    fn new(linter: &Linter, tree: ErasedSegment, file: TemplatedFile) -> Result<Self> {
        let mask = mask(linter, &tree, &file.source_str)?;
        let whole_lines = if mask.is_some() {
            lines_with_noqa(&file.source_str)
        } else {
            Vec::new()
        };
        Ok(Self {
            tree,
            file,
            mask,
            whole_lines,
        })
    }
}

impl Fixer<'_> {
    pub(super) fn fix(
        &self,
        tables: &Tables,
        tree: ErasedSegment,
        file: &TemplatedFile,
        trail: &mut Trail<'_>,
    ) -> Result<ErasedSegment> {
        let mut versions: HashSet<String> = HashSet::from([tree.raw().to_string()]);
        let mut judged = vec![0; self.rules.len()];
        let mut version = Version::new(self.linter, tree, file.clone())?;
        for phase in [LintPhase::Main, LintPhase::Post] {
            let passes = match phase {
                LintPhase::Main => self.passes,
                LintPhase::Post => PASSES_AFTER_MAIN,
            };
            for pass in 0..passes {
                let is_first = phase == LintPhase::Main && pass == 0;
                let before = versions.len();
                for (rule, judged) in self.rules.iter().zip(&mut judged) {
                    let is_later = phase == LintPhase::Post && rule.lint_phase() != phase;
                    let is_judged = *judged == versions.len();
                    if is_later || is_judged || !(is_first || rule.is_fix_compatible()) {
                        continue;
                    }
                    *judged = versions.len();
                    let next = self.apply(rule, tables, &version, is_first, trail);
                    let Some(Applied {
                        tree,
                        keeps_places,
                        fixes,
                    }) = next.filter(|next| versions.insert(next.tree.raw().to_string()))
                    else {
                        continue;
                    };
                    if let Some(fixes) = fixes {
                        let round = Round {
                            code: rule.code(),
                            root: &version.tree,
                            fixes,
                        };
                        trail.follow(round, &tree);
                    }
                    version = if keeps_places {
                        Version { tree, ..version }
                    } else {
                        let file = TemplatedFile::from(tree.raw().as_str());
                        Version::new(self.linter, tree, file)?
                    };
                }
                if versions.len() == before {
                    break;
                }
            }
        }
        Ok(version.tree)
    }

    fn apply(
        &self,
        rule: &ErasedRule,
        tables: &Tables,
        version: &Version,
        is_first: bool,
        trail: &mut Trail<'_>,
    ) -> Option<Applied> {
        let Version {
            tree,
            file,
            mask,
            whole_lines,
        } = version;
        let mut edits = Fixes::default();
        let mut explained = explains_its_changes(rule.code()).then(Fixes::default);
        let changes_case = rule.code().starts_with("CP");
        let config = self.linter.config();
        crawl(
            rule,
            tables,
            self.dialect,
            file,
            tree.clone(),
            config,
            &mut |result| {
                let is_masked = |mask: &IgnoreMask| mask.is_masked(&result, Some(rule), is_first);
                if mask.as_ref().is_some_and(is_masked)
                    || (!whole_lines.is_empty()
                        && !ONLY_EMPTY_LINES.contains(&rule.code())
                        && result
                            .fixes
                            .iter()
                            .any(|fix| splits_or_joins(fix, whole_lines)))
                {
                    return;
                }
                if changes_case {
                    trail.read_as_keywords(&result);
                }
                if let Some(explained) = &mut explained {
                    compute_anchor_edit_info(explained, result.fixes.clone());
                }
                compute_anchor_edit_info(&mut edits, result.fixes);
            },
        )
        .ok()?;
        if edits.is_empty() {
            return None;
        }
        let accepting = Parser::from(self.no_grammar);
        let mut unchecked: ParseContext<'_> = (&accepting).into();
        let (fixed, ..) = tree.apply_fixes_with_options(&mut edits, &mut unchecked, false);
        if !fixed.get_raw_segments().iter().all(has_a_place) {
            let again = self.read(tables, &fixed).filter(|_| self.reads_again);
            return again.map(|tree| Applied {
                tree,
                keeps_places: false,
                fixes: explained,
            });
        }
        let is_good = reads_the_same(tree, &fixed) || self.read(tables, &fixed).is_some();
        is_good.then_some(Applied {
            tree: fixed,
            keeps_places: true,
            fixes: explained,
        })
    }

    fn read(&self, tables: &Tables, tree: &ErasedSegment) -> Option<ErasedSegment> {
        let file = TemplatedFile::from(tree.raw().as_str());
        let (tokens, errors) = Linter::lex_templated_file(tables, file, self.dialect);
        let tokens = tokens.filter(|_| errors.is_empty())?;
        parser(self.linter.config(), self.dialect)
            .parse(tables, &tokens)
            .ok()?
            .filter(|tree| !tree.descendant_type_set().contains(SyntaxKind::Unparsable))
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
                |segment: &ErasedSegment| ALWAYS_APART.contains(&segment.raw().as_str());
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
