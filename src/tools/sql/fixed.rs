use std::path::Path;

use anyhow::{Result, anyhow};
use sqruff_lib::core::config::{FluffConfig, Value};
use sqruff_lib::core::linter::core::Linter;

use super::guard::{self, Allowed, Difference};
use super::rules;

pub(super) const BYTE_ORDER_MARK: char = '\u{feff}';

pub(super) enum Fixed {
    Text(String),
    Unparsed(String),
    Refused(Difference),
}

pub(super) struct Setup {
    linter: Linter,
    config: FluffConfig,
    any_case: bool,
    comments_leave_statements: bool,
}

fn only_moves_text(code: &str) -> bool {
    code.starts_with("LT") || matches!(code, "CP01" | "CP04" | "JJ01")
}

pub(super) fn with_rules(config: &FluffConfig, parse_errors: bool) -> Result<Linter> {
    let linter = Linter::new(config.clone(), None, None, parse_errors).map_err(|e| anyhow!(e))?;
    linter
        .set_ruleset(&rules::RULES)
        .map_err(|error| anyhow!("{}", error.value))?;
    Ok(linter)
}

fn codes(linter: &Linter) -> Result<Vec<&'static str>> {
    Ok(linter
        .rules()
        .map_err(|error| anyhow!("{}", error.value))?
        .iter()
        .map(|rule| rule.code())
        .collect())
}

impl Setup {
    pub(super) fn new(mut config: FluffConfig, text: &str, only_layout: bool) -> Result<Self> {
        config
            .process_raw_file_for_config(text)
            .map_err(|error| anyhow!("{}", error.value))?;
        let mut linter = with_rules(&config, true)?;
        let mut codes = codes(&linter)?;
        if only_layout {
            codes.retain(|code| only_moves_text(code));
            let allowed = codes
                .iter()
                .map(|code| Value::String((*code).into()))
                .collect();
            config.set_core_override("rule_allowlist", Value::Array(allowed));
            linter = with_rules(&config, true)?;
        }
        let has = |names: &[&str]| codes.iter().any(|code| names.contains(code));
        Ok(Self {
            any_case: has(&["CP02", "CP03", "CP05"]),
            comments_leave_statements: has(&["CV06"]),
            linter,
            config,
        })
    }

    pub(super) fn fix(&self, path: &Path, source: &str) -> Result<Fixed> {
        let text = source.strip_prefix(BYTE_ORDER_MARK).unwrap_or(source);
        rules::start_recording(only_moves_text);
        let linted = self
            .linter
            .lint_string(text, Some(path.to_string_lossy().into_owned()), true)
            .map_err(|error| anyhow!("{}", error.value));
        let changes = rules::take_recorded();
        let file = linted?;
        let unparsable_ok = self
            .config
            .get("fix_even_unparsable", "core")
            .as_bool()
            .unwrap_or(false);
        if file.has_parse_or_templating_errors() && !unparsable_ok {
            let line = file
                .violations()
                .iter()
                .find(|violation| violation.rule_code() == "PRS")
                .map_or(1, |violation| violation.line_no);
            let dialect = self.config.dialect_kind();
            return Ok(Fixed::Unparsed(format!(
                "could not be parsed as {} SQL at line {line}",
                dialect.as_ref()
            )));
        }
        let ending = line_ending(text);
        let mut fixed = String::with_capacity(source.len());
        fixed.push_str(source.get(..source.len() - text.len()).unwrap_or(""));
        let mut at = 0;
        for patch in file.source_patches() {
            fixed.push_str(text.get(at..patch.source_slice.start).unwrap_or(""));
            if ending == "\n" {
                fixed.push_str(&patch.fixed_raw);
            } else {
                fixed.push_str(&patch.fixed_raw.replace('\n', ending));
            }
            at = patch.source_slice.end;
        }
        fixed.push_str(text.get(at..).unwrap_or(""));
        if fixed == source {
            return Ok(Fixed::Text(fixed));
        }
        let allowed = Allowed {
            dialect: self.config.get_dialect(),
            any_case: self.any_case,
            comments_leave_statements: self.comments_leave_statements,
            changes,
        };
        Ok(match guard::compare(source, &fixed, &allowed) {
            Ok(()) => Fixed::Text(fixed),
            Err(difference) => Fixed::Refused(difference),
        })
    }
}

fn line_ending(text: &str) -> &'static str {
    let lines = memchr::memchr_iter(b'\n', text.as_bytes()).count();
    let pairs = memchr::memmem::find_iter(text.as_bytes(), b"\r\n").count();
    if pairs * 2 > lines { "\r\n" } else { "\n" }
}
