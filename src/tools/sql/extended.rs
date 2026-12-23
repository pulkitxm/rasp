use hashbrown::{HashMap, HashSet};
use sqruff_lib::core::linter::common::ParsedString;
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::linter::linted_file::LintedFile;
use sqruff_lib::core::rules::noqa::IgnoreMask;
use sqruff_lib::core::rules::{ErasedRule, LintPhase, LintResult, crawl};
use sqruff_lib_core::dialects::Dialect;
use sqruff_lib_core::dialects::syntax::SyntaxKind;
use sqruff_lib_core::errors::SQLFluffUserError;
use sqruff_lib_core::linter::compute_anchor_edit_info;
use sqruff_lib_core::parser::Parser;
use sqruff_lib_core::parser::context::ParseContext;
use sqruff_lib_core::parser::segments::fix::FixPatch;
use sqruff_lib_core::parser::segments::{ErasedSegment, Tables};
use sqruff_lib_core::templaters::{TemplateSliceKind, TemplatedFile};

const LAST_PASSES: usize = 2;

pub(super) fn unread_line(parsed: &ParsedString) -> Option<usize> {
    let lines = parsed.violations.iter().map(|problem| problem.line_no);
    (!is_read(parsed)).then(|| lines.min().unwrap_or_default())
}

fn is_read(parsed: &ParsedString) -> bool {
    let is_read = |tree: &ErasedSegment| {
        !tree.is_type(SyntaxKind::Unparsable)
            && !tree.descendant_type_set().contains(SyntaxKind::Unparsable)
    };
    parsed.violations.is_empty()
        && parsed.alternate_variants.is_empty()
        && parsed.tree.as_ref().is_some_and(is_read)
}

pub(super) fn fix(
    linter: &Linter,
    dialect: &Dialect,
    tables: &Tables,
    parsed: ParsedString,
) -> Result<LintedFile, SQLFluffUserError> {
    let Some(tree) = parsed.tree.clone().filter(|_| is_read(&parsed)) else {
        return linter.lint_parsed(tables, parsed, true);
    };
    let tree = Fixer::new(linter, dialect, tables, &parsed.templated_file, &tree)?.run(tree)?;
    let patches = patches(&tree, &parsed.templated_file);
    Ok(LintedFile::new(
        parsed.filename,
        patches,
        parsed.templated_file,
        parsed.newline_map,
        Vec::new(),
        false,
        None,
    ))
}

struct Fixer<'a> {
    linter: &'a Linter,
    dialect: &'a Dialect,
    tables: &'a Tables,
    file: &'a TemplatedFile,
    ignored: Option<IgnoreMask>,
    skips_templated: bool,
    seen: HashSet<(String, bool)>,
}

impl<'a> Fixer<'a> {
    fn new(
        linter: &'a Linter,
        dialect: &'a Dialect,
        tables: &'a Tables,
        file: &'a TemplatedFile,
        tree: &ErasedSegment,
    ) -> Result<Self, SQLFluffUserError> {
        let config = linter.config();
        let is_on = |key| config.get(key, "core").as_bool();
        let except = config.get("disable_noqa_except", "core").as_string();
        let except = except.filter(|value| !value.is_empty());
        let ignored = if is_on("disable_noqa") == Some(true) && except.is_none() {
            None
        } else {
            let pack = linter.get_rulepack()?;
            let names = Linter::allowed_rule_ref_map(pack.reference_map(), except);
            Some(IgnoreMask::from_tree(tree, &names).0)
        };
        Ok(Self {
            linter,
            dialect,
            tables,
            file,
            ignored,
            skips_templated: is_on("ignore_templated_areas") != Some(false),
            seen: HashSet::from([(tree.raw().to_string(), false)]),
        })
    }

    fn run(mut self, mut tree: ErasedSegment) -> Result<ErasedSegment, SQLFluffUserError> {
        let limit = self.linter.config().get("runaway_limit", "core").as_int();
        let limit = limit.and_then(|limit| usize::try_from(limit).ok());
        let rules = self.linter.rules()?;
        for (phase, limit) in [
            (LintPhase::Main, limit.unwrap_or(1)),
            (LintPhase::Post, LAST_PASSES),
        ] {
            for pass in 0..limit {
                let is_first = phase == LintPhase::Main && pass == 0;
                let mut changed = false;
                for rule in rules {
                    let is_later = phase == LintPhase::Post && rule.lint_phase() != phase;
                    if is_later || !(is_first || rule.is_fix_compatible()) {
                        continue;
                    }
                    if let Some(new) = self.apply(rule, &tree, is_first) {
                        tree = new;
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }
        }
        Ok(tree)
    }

    fn apply(
        &mut self,
        rule: &ErasedRule,
        tree: &ErasedSegment,
        is_first: bool,
    ) -> Option<ErasedSegment> {
        let config = self.linter.config();
        let mut edits = HashMap::default();
        let found = crawl(
            rule,
            self.tables,
            self.dialect,
            self.file,
            tree.clone(),
            config,
            &mut |result: LintResult| {
                let is_ignored = self
                    .ignored
                    .as_ref()
                    .is_some_and(|mask| mask.is_masked(&result, Some(rule), is_first));
                if !is_ignored && (!result.fixes.is_empty() || !self.is_templated(rule, &result)) {
                    compute_anchor_edit_info(&mut edits, result.fixes);
                }
            },
        );
        if found.is_err() || edits.is_empty() {
            return None;
        }
        let limits = Parser::from(config);
        let mut context = ParseContext::new_with_limits(
            self.dialect,
            limits.indentation_config(),
            limits.max_parse_depth(),
            limits.max_parse_nodes(),
        );
        let (new, _, _, is_valid) = tree.apply_fixes(&mut edits, &mut context);
        let state = (
            new.raw().to_string(),
            !new.get_all_source_fixes().is_empty(),
        );
        (is_valid && self.seen.insert(state)).then_some(new)
    }

    fn is_templated(&self, rule: &ErasedRule, result: &LintResult) -> bool {
        self.skips_templated
            && !rule.targets_templated()
            && result.anchor_in_templated_section()
            && !result.anchor_in_semantically_literal_templated_section()
    }
}

fn patches(tree: &ErasedSegment, file: &TemplatedFile) -> Vec<FixPatch> {
    let mut seen = HashSet::new();
    let mut kept: Vec<_> = tree
        .iter_patches(file)
        .into_iter()
        .filter(|patch| {
            let slices = file.raw_slices_spanning_source_slice(&patch.source_slice);
            let is_literal = slices
                .iter()
                .all(|slice| slice.has_slice_kind(TemplateSliceKind::Literal));
            let starts_a_slice = patch.is_zero_length_source()
                && slices
                    .first()
                    .is_some_and(|slice| slice.source_idx == patch.source_slice.start);
            seen.insert(patch.dedupe_tuple())
                && (is_literal || patch.is_source_fix() || starts_a_slice)
        })
        .collect();
    kept.sort_by_key(|patch| patch.source_slice.start);
    kept
}
