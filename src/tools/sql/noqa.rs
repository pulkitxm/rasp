use std::collections::HashSet;
use std::ops::Range;

use anyhow::{Result, anyhow};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::rules::noqa::IgnoreMask;
use sqruff_lib::core::rules::{ErasedRule, LintResult};
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::lint_fix::LintFix;
use sqruff_lib_core::parser::segments::ErasedSegment;

const ONLY_EMPTY_LINES: &[&str] = &["LT12", "LT13", "LT15"];
const NEEDED_BY_INDENTS: &[&str] = &["LT02", "LT09", "LT11", "LT14"];
const MOST_ATTEMPTS: usize = 4;

#[derive(Default)]
pub(super) struct KeptStatements {
    numbers: HashSet<usize>,
    attempts: usize,
    known: usize,
}

impl KeptStatements {
    pub(super) fn has_grown(&mut self) -> bool {
        let grown = self.numbers.len() > self.known && self.attempts < MOST_ATTEMPTS;
        if grown {
            self.known = self.numbers.len();
            self.attempts += 1;
        }
        grown
    }

    fn contains(&self, number: usize) -> bool {
        self.attempts >= MOST_ATTEMPTS || self.numbers.contains(&number)
    }
}

pub(super) struct Noqa {
    mask: IgnoreMask,
    lines: Vec<Range<usize>>,
    statements: Vec<Range<usize>>,
}

impl Noqa {
    pub(super) fn of(linter: &Linter, tree: &ErasedSegment, text: &str) -> Result<Option<Self>> {
        if !is_in(text) {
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
        let tokens = tree.get_raw_segments();
        let comments = tokens
            .iter()
            .filter(|token| token.is_comment() && is_in(token.raw()));
        let statements = tree.recursive_crawl(
            &SyntaxSet::single(SyntaxKind::Statement),
            false,
            &SyntaxSet::EMPTY,
            true,
        );
        Ok(Some(Self {
            mask: IgnoreMask::from_tree(tree, &rules).0,
            lines: comments
                .filter_map(place)
                .map(|place| lines_of(text, &place))
                .collect(),
            statements: statements.iter().filter_map(place).collect(),
        }))
    }

    pub(super) fn allows(
        &self,
        rule: &ErasedRule,
        result: &LintResult,
        kept: &mut KeptStatements,
    ) -> bool {
        let is_masked = |anchor: Option<ErasedSegment>| {
            let there = LintResult::new(anchor, Vec::new(), None, None);
            self.mask.is_masked(&there, Some(rule), false)
        };
        let code = rule.code();
        let changing: Vec<_> = result
            .fixes
            .iter()
            .filter(|fix| !ONLY_EMPTY_LINES.contains(&code) && changes_lines(fix))
            .collect();
        let is_protected = is_masked(result.anchor.clone())
            || result
                .fixes
                .iter()
                .any(|fix| is_masked(Some(fix.anchor().clone())))
            || changing.iter().any(|fix| self.touches_a_line(fix));
        if is_protected {
            if NEEDED_BY_INDENTS.contains(&code) {
                let numbers = changing.iter().filter_map(|fix| self.statement(fix));
                kept.numbers.extend(numbers);
            }
            return false;
        }
        let is_kept = |fix: &LintFix| {
            self.statement(fix)
                .is_some_and(|number| kept.contains(number))
        };
        let changes_a_kept_one = changing.into_iter().any(is_kept)
            || (code == "LT02" && result.fixes.iter().any(is_kept));
        !changes_a_kept_one
    }

    fn touches_a_line(&self, fix: &LintFix) -> bool {
        place(fix.anchor()).is_none_or(|place| {
            self.lines
                .iter()
                .any(|line| place.start <= line.end && line.start <= place.end)
        })
    }

    fn statement(&self, fix: &LintFix) -> Option<usize> {
        let start = place(fix.anchor())?.start;
        let number = self
            .statements
            .partition_point(|statement| statement.start <= start)
            .checked_sub(1)?;
        self.statements
            .get(number)
            .is_some_and(|statement| start < statement.end)
            .then_some(number)
    }
}

fn is_in(text: &str) -> bool {
    memchr::memmem::find(text.as_bytes(), b"noqa").is_some()
}

fn place(segment: &ErasedSegment) -> Option<Range<usize>> {
    segment
        .get_position_marker()
        .map(|marker| marker.source_slice.clone())
}

fn lines_of(text: &str, place: &Range<usize>) -> Range<usize> {
    let before = text.get(..place.start).unwrap_or("");
    let after = text.get(place.end..).unwrap_or("");
    let start = before.rfind('\n').map_or(0, |end| end + 1);
    let line = after.split('\n').next().unwrap_or("");
    start..place.end + line.trim_end_matches('\r').len()
}

fn changes_lines(fix: &LintFix) -> bool {
    let count = |parts: &[ErasedSegment]| -> usize {
        parts
            .iter()
            .map(|part| part.raw().matches('\n').count())
            .sum()
    };
    match fix {
        LintFix::Delete { anchor } => anchor.raw().contains('\n'),
        LintFix::Replace { anchor, edit, .. } => count(std::slice::from_ref(anchor)) != count(edit),
        LintFix::CreateBefore { edit, .. } | LintFix::CreateAfter { edit, .. } => count(edit) > 0,
    }
}
