use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use hashbrown::HashMap;
use sqruff_lib::core::config::{FluffConfig, Value};
use sqruff_lib::core::linter::core::Linter;
use sqruff_lib::core::rules::context::RuleContext;
use sqruff_lib::core::rules::crawlers::Crawler;
use sqruff_lib::core::rules::{Erased as _, ErasedRule, LintResult, Rule, RuleGroups, RuleSet};
use sqruff_lib::rules::layout::lt07::RuleLT07;
use sqruff_lib_core::dialects::syntax::SyntaxKind;
use sqruff_lib_core::lint_fix::LintFix;
use sqruff_lib_core::parser::segments::{ErasedSegment, SegmentBuilder};

use super::Found;
use crate::diagnostic::Severity;

pub(crate) fn is_sql(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("sql"))
}

#[derive(Debug)]
struct EveryCteBracket;

impl Rule for EveryCteBracket {
    fn load_from_config(&self, _config: &HashMap<String, Value>) -> Result<ErasedRule, String> {
        Ok(Self.erased())
    }

    fn code(&self) -> &'static str {
        RuleLT07.code()
    }

    fn name(&self) -> &'static str {
        RuleLT07.name()
    }

    fn description(&self) -> &'static str {
        RuleLT07.description()
    }

    fn long_description(&self) -> &'static str {
        RuleLT07.long_description()
    }

    fn groups(&self) -> &'static [RuleGroups] {
        RuleLT07.groups()
    }

    fn is_fix_compatible(&self) -> bool {
        RuleLT07.is_fix_compatible()
    }

    fn crawl_behaviour(&self) -> Crawler {
        RuleLT07.crawl_behaviour()
    }

    fn eval(&self, context: &RuleContext<'_>) -> Vec<LintResult> {
        context
            .segment
            .segments()
            .iter()
            .filter(|segment| segment.is_type(SyntaxKind::CommonTableExpression))
            .filter_map(bracket_after_code)
            .map(|bracket| {
                let newline = SegmentBuilder::newline(context.tables.next_id(), "\n");
                let fix = LintFix::create_before(bracket.clone(), vec![newline]);
                LintResult::new(Some(bracket), vec![fix], None, None)
            })
            .collect()
    }
}

fn bracket_after_code(cte: &ErasedSegment) -> Option<ErasedSegment> {
    let body = cte
        .segments()
        .iter()
        .rfind(|segment| segment.is_type(SyntaxKind::Bracketed))?;
    let closing = body
        .segments()
        .iter()
        .find(|segment| segment.is_type(SyntaxKind::EndBracket))?;
    let raws = body.get_raw_segments();
    let ends_line = |segment: &ErasedSegment| {
        segment.is_type(SyntaxKind::Newline)
            || (segment.is_type(SyntaxKind::Placeholder) && segment.source_str() == "\n")
    };
    let before = raws
        .iter()
        .rev()
        .skip_while(|segment| *segment != closing)
        .skip(1)
        .find(|segment| {
            !matches!(
                segment.get_type(),
                SyntaxKind::Indent
                    | SyntaxKind::Implicit
                    | SyntaxKind::Dedent
                    | SyntaxKind::Whitespace
            )
        })?;
    (raws.iter().any(ends_line) && !ends_line(before)).then(|| closing.clone())
}

fn ruleset() -> RuleSet {
    sqruff_lib::rules::rules()
        .into_iter()
        .map(|rule| {
            if rule.code() == RuleLT07.code() {
                EveryCteBracket.erased()
            } else {
                rule
            }
        })
        .collect()
}

fn quiet() {
    if log::max_level() > log::LevelFilter::Warn {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

fn config(root: &Path) -> Result<FluffConfig> {
    FluffConfig::from_path(root, None, false, None).map_err(|error| anyhow!("{}", error.value))
}

fn linter(root: &Path, parse_errors: bool) -> Result<(Linter, FluffConfig)> {
    quiet();
    let config = config(root)?;
    let linter = Linter::new(config.clone(), None, None, parse_errors).map_err(|e| anyhow!(e))?;
    linter
        .set_ruleset(&ruleset())
        .map_err(|error| anyhow!("{}", error.value))?;
    Ok((linter, config))
}

fn fix_text(linter: &Linter, config: &FluffConfig, path: &Path, text: &str) -> Result<String> {
    let file = linter
        .lint_string(text, Some(path.to_string_lossy().into_owned()), true)
        .map_err(|error| anyhow!("{}", error.value))?;
    let unparsable_ok = config
        .get("fix_even_unparsable", "core")
        .as_bool()
        .unwrap_or(false);
    if !file.has_fixes() || (file.has_parse_or_templating_errors() && !unparsable_ok) {
        return Ok(text.to_owned());
    }
    Ok(file.fix_string())
}

pub(crate) fn format(path: &Path, text: &str) -> Result<String> {
    let root = std::env::current_dir()?;
    let (linter, config) = linter(&root, true)?;
    fix_text(&linter, &config, path, text)
}

pub(crate) fn fix(root: &Path, files: &[PathBuf]) -> Result<usize> {
    let (linter, config) = linter(root, true)?;
    let mut fixed = 0;
    for file in files {
        let text = std::fs::read_to_string(file)?;
        let updated = fix_text(&linter, &config, file, &text)?;
        if updated != text {
            std::fs::write(file, updated)?;
            fixed += 1;
        }
    }
    Ok(fixed)
}

pub(crate) fn lint(root: &Path, files: &[PathBuf]) -> Result<Vec<Found>> {
    let (linter, _) = linter(root, false)?;
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(file)?;
        let linted = linter
            .lint_string(&text, Some(file.to_string_lossy().into_owned()), false)
            .map_err(|error| anyhow!("{}", error.value))?;
        let rel = crate::engine::relative(root, file);
        for violation in linted.violations() {
            found.push(Found {
                rule: format!("sqruff/{}", violation.rule_code()),
                severity: if violation.warning {
                    Severity::Warn
                } else {
                    Severity::Error
                },
                path: rel.clone(),
                line: violation.line_no,
                column: violation.line_pos,
                end_line: violation.line_no,
                end_column: violation.line_pos,
                message: violation.description.clone(),
                fixes: Vec::new(),
            });
        }
    }
    Ok(found)
}
