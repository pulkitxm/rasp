pub mod access;
mod accessors;
pub mod attributes;
mod baseline;
pub mod braces;
mod branches;
pub mod calls;
mod certain;
pub mod code_lines;
pub mod commands;
pub mod config;
pub mod config_file;
mod custom_rules;
pub mod declarations;
pub mod effects;
pub mod escapes;
pub mod file;
mod fix_safety;
pub mod folding;
pub mod geometry;
mod kinds;
pub mod layout;
#[cfg(test)]
pub mod layout_testing;
mod loose;
#[cfg(test)]
mod marked;
pub mod modifiers;
pub mod names;
pub mod options;
pub mod ordering;
pub mod patterns;
pub mod project;
pub mod quick;
pub mod report;
pub mod rules;
pub mod scope;
pub mod scopes;
pub mod super_calls;
mod swift_version;
pub mod test_classes;
#[cfg(test)]
mod testing;
mod trivia;
pub mod visible_names;
pub mod written;

use std::borrow::Cow;
use std::path::Path;
use std::sync::PoisonError;

use rustc_hash::FxHashSet;
use serde_yaml_ng::Value;

use crate::arena::Arena;
use crate::parser::{
    INCOMPLETE_TREE, LanguageMode, ParseError, SyntaxError, parse_source_file_despite_warnings,
};
use branches::without_skipped_branches;
use commands::Commands;
use config::Configuration;
use custom_rules::CUSTOM_RULES;
use file::{File, Location};
use fix_safety::Policy;
use options::{Options, Reads, Severity};
use report::{Accepted, Edit, Layout, Report, Violation};
use rules::{Rule, SUPERFLUOUS_DISABLE_COMMAND};
use written::{Formatter, default_settings};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LintError {
    InvalidSyntax(SyntaxError),
    Unfinished(String),
}

impl std::fmt::Display for LintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSyntax(error) => error.fmt(f),
            Self::Unfinished(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for LintError {}

impl From<SyntaxError> for LintError {
    fn from(error: SyntaxError) -> Self {
        Self::InvalidSyntax(error)
    }
}

const RULES_THAT_MISS_SKIPPED_CODE: [&str; 28] = [
    "accessibility_label_for_image",
    "accessibility_trait_for_button",
    "async_without_await",
    "balanced_xctest_lifecycle",
    "convenience_type",
    "empty_xctest_method",
    "extension_access_modifier",
    "file_name",
    "file_types_order",
    "let_var_whitespace",
    "no_magic_numbers",
    "operator_usage_whitespace",
    "overridden_super_call",
    "override_in_extension",
    "required_deinit",
    "required_enum_case",
    "unavailable_function",
    "unneeded_escaping",
    "unneeded_override",
    "unneeded_synthesized_initializer",
    "unneeded_throws_rethrows",
    "unused_closure_parameter",
    "unused_control_flow_label",
    "unused_enumerated",
    "unused_parameter",
    "unused_setter_value",
    "vertical_whitespace_between_cases",
    SUPERFLUOUS_DISABLE_COMMAND,
];

#[derive(Debug, PartialEq, Eq)]
pub struct Checked {
    pub violations: Vec<Violation>,
    pub rules_left_out: Vec<&'static str>,
}

pub fn lint(
    path: &Path,
    source: &str,
    config: &Configuration,
) -> Result<Vec<Violation>, LintError> {
    check(path, source, config, &Formatter::new(&default_settings))
        .map(|checked| checked.violations)
}

pub fn check(
    path: &Path,
    source: &str,
    config: &Configuration,
    formatter: &Formatter<'_>,
) -> Result<Checked, LintError> {
    let source = with_line_feeds(source);
    let error = match lint_text(path, [&source, &source], config, formatter) {
        Err(LintError::InvalidSyntax(error)) => error,
        result => {
            return result.map(|violations| Checked {
                violations,
                rules_left_out: Vec::new(),
            });
        }
    };
    let Some(readable) = without_skipped_branches(&source) else {
        return Err(LintError::InvalidSyntax(error));
    };
    match lint_text(path, [&source, &readable.text], config, formatter) {
        Err(LintError::InvalidSyntax(_)) => Err(LintError::InvalidSyntax(error)),
        Err(unfinished) => Err(unfinished),
        Ok(mut violations) => {
            violations.retain(|violation| {
                !readable.skips(violation.location.line)
                    && !RULES_THAT_MISS_SKIPPED_CODE.contains(&violation.rule.as_ref())
            });
            Ok(Checked {
                violations,
                rules_left_out: config
                    .enabled_rules()
                    .map(|rule| rule.id)
                    .filter(|id| RULES_THAT_MISS_SKIPPED_CODE.contains(id))
                    .collect(),
            })
        }
    }
}

fn lint_text(
    path: &Path,
    [source, readable]: [&str; 2],
    config: &Configuration,
    formatter: &Formatter<'_>,
) -> Result<Vec<Violation>, LintError> {
    let mut found = Vec::new();
    with_readable_file(path, [source, readable], formatter, |file| {
        let commands = Commands::new(file);
        let superfluous = config
            .enabled_rules()
            .find(|rule| rule.id == SUPERFLUOUS_DISABLE_COMMAND)
            .map(|rule| config.options(rule).severity(Severity::Warning));
        let mut keep = |identifiers: &[&str],
                        violations: Vec<Violation>,
                        accepted: &Accepted,
                        superfluous: Option<Severity>| {
            if let Some(severity) = superfluous {
                found.extend(commands.superfluous(identifiers, &violations, severity));
            }
            found.extend(
                violations
                    .into_iter()
                    .filter(|violation| commands.is_enabled(identifiers, violation.location))
                    .filter(|violation| !is_written(file, accepted, violation.location)),
            );
        };
        for rule in config.enabled_rules() {
            let mut report = run(rule, file, &config.options(rule));
            report
                .violations
                .retain(|violation| can_be_reported(source, violation));
            let accepted = config.accepted_from_formatter(rule, report.written_by_formatter);
            let superfluous = superfluous.filter(|_| !config.may_be_repaired_by_formatter(rule));
            keep(
                &rule.identifiers(),
                report.violations,
                &accepted,
                superfluous,
            );
        }
        for (rule, mut violations) in custom_rules::check(file, config.enabled_custom_rules())? {
            violations.retain(|violation| can_be_reported(source, violation));
            keep(
                &[&rule.id, CUSTOM_RULES],
                violations,
                &Accepted::default(),
                superfluous,
            );
        }
        if let Some(severity) = superfluous {
            found.extend(commands.unknown_rules(&config.custom_rule_ids(), severity));
        }
        Ok(())
    })?
    .map_err(LintError::Unfinished)?;
    for violation in &mut found {
        violation.severity = config.reported_severity(violation.severity);
    }
    found.sort_by(|a, b| (a.location, &a.rule).cmp(&(b.location, &b.rule)));
    Ok(found)
}

fn is_written(file: &File<'_>, accepted: &Accepted, location: Location) -> bool {
    match accepted.get(&location) {
        None => false,
        Some(Layout::Always) => true,
        Some(Layout::Kept(lines)) => file.written.keeps_lines(lines),
        Some(Layout::KeptHead(head)) => file.written.keeps_head(head),
        Some(Layout::Wrapped(head)) => file.written.wraps(head, || {
            let gaps = accepted.values().filter_map(|layout| match layout {
                Layout::Wrapped(head) => Some(head.gap.clone()),
                _ => None,
            });
            gaps.collect()
        }),
    }
}

const MAXIMUM_PASSES: usize = 10;

#[derive(Debug, PartialEq, Eq)]
pub struct Corrected {
    pub text: String,
    pub rules: Vec<&'static str>,
}

pub fn fix(path: &Path, source: &str, config: &Configuration) -> Result<String, SyntaxError> {
    correct(path, source, config, &Formatter::new(&default_settings))
        .map(|corrected| corrected.text)
}

pub fn correct(
    path: &Path,
    source: &str,
    config: &Configuration,
    formatter: &Formatter<'_>,
) -> Result<Corrected, SyntaxError> {
    let start = with_line_feeds(source);
    let mut rules: Vec<&Rule> = config.enabled_rules().collect();
    let mut text = start.clone().into_owned();
    let mut made = Vec::new();
    let mut passes = 0;
    loop {
        let changed = fix_once((path, formatter), &mut text, config, &rules)?;
        passes += 1;
        if changed.is_empty() {
            break;
        }
        if passes == MAXIMUM_PASSES {
            rules.retain(|rule| !changed.contains(&rule.id));
            text = start.clone().into_owned();
            made.clear();
            passes = 0;
        } else {
            made.extend(changed);
        }
    }
    made.sort_unstable();
    made.dedup();
    Ok(if text == start {
        Corrected {
            text: source.to_owned(),
            rules: Vec::new(),
        }
    } else {
        Corrected {
            text: with_line_breaks_of(source, &text),
            rules: made,
        }
    })
}

fn with_line_breaks_of(source: &str, fixed: &str) -> String {
    if !source.contains("\r\n") {
        return fixed.to_owned();
    }
    let old: Vec<&str> = source.split_inclusive('\n').collect();
    let new: Vec<&str> = fixed.split_inclusive('\n').collect();
    let is_same = |(old, new): &(&&str, &&str)| {
        old.trim_end_matches(['\r', '\n']) == new.trim_end_matches('\n')
            && old.ends_with('\n') == new.ends_with('\n')
    };
    let first = old.iter().zip(&new).take_while(is_same).count();
    let (start, old_rest) = old.split_at(first);
    let (_, new_rest) = new.split_at(first);
    let last = old_rest
        .iter()
        .rev()
        .zip(new_rest.iter().rev())
        .take_while(is_same)
        .count();
    let (_, end) = old_rest.split_at(old_rest.len() - last);
    let (changed, _) = new_rest.split_at(new_rest.len() - last);
    let windows = old.iter().filter(|line| line.ends_with("\r\n")).count();
    let line_break = if windows * 2 >= old.len() {
        "\r\n"
    } else {
        "\n"
    };
    let changed = changed.iter().map(|line| {
        line.strip_suffix('\n').map_or_else(
            || (*line).to_owned(),
            |text| {
                let line_break = if text.ends_with('\r') {
                    "\r\n"
                } else {
                    line_break
                };
                format!("{text}{line_break}")
            },
        )
    });
    let middle: String = changed.collect();
    [start.concat(), middle, end.concat()].concat()
}

fn fix_once(
    (path, formatter): (&Path, &Formatter<'_>),
    text: &mut String,
    config: &Configuration,
    rules: &[&Rule],
) -> Result<Vec<&'static str>, SyntaxError> {
    let mut changed = Vec::new();
    let mut rules = rules.iter();
    while let Some((rule, fixed)) = with_file(path, text, formatter, |file| {
        let commands = Commands::new(file);
        rules.find_map(|rule| {
            let report = run(rule, file, &config.options(rule));
            let accepted = config.accepted_from_formatter(rule, report.written_by_formatter);
            let mut edits = report.edits;
            edits.retain(|edit| {
                commands.is_enabled(&rule.identifiers(), edit.location)
                    && !is_written(file, &accepted, edit.location)
            });
            let fixed = with_valid_edits(file, text, fix_safety::policy(rule.id), edits);
            (fixed != *text).then_some((rule, fixed))
        })
    })? {
        *text = fixed;
        changed.push(rule.id);
    }
    Ok(changed)
}

fn can_be_reported(source: &str, violation: &Violation) -> bool {
    let is_empty = source.is_empty() || source == "\n";
    let is_shebang = violation.location.line == 1 && source.starts_with("#!");
    !is_empty && !is_shebang
}

fn run<'r, 'a>(rule: &Rule, file: &'r File<'a>, options: &Options) -> Report<'r, 'a> {
    let mut report = Report::new(file, rule.id, options.severity(rule.severity));
    (rule.check)(file, options, &mut report);
    report
}

const SAMPLE: &str = "let sample = 1\n";

fn reads_of(rule: &Rule, value: &Value) -> Reads {
    let (options, reads) = Options::recorded(value.clone());
    let formatter = Formatter::new(&default_settings);
    _ = with_file(Path::new("sample.swift"), SAMPLE, &formatter, |file| {
        drop(run(rule, file, &options));
    });
    std::mem::take(&mut *reads.lock().unwrap_or_else(PoisonError::into_inner))
}

fn with_file<T>(
    path: &Path,
    source: &str,
    formatter: &Formatter<'_>,
    read: impl FnOnce(&File<'_>) -> T,
) -> Result<T, SyntaxError> {
    with_readable_file(path, [source, source], formatter, read)
}

fn with_readable_file<T>(
    path: &Path,
    [source, readable]: [&str; 2],
    formatter: &Formatter<'_>,
    read: impl FnOnce(&File<'_>) -> T,
) -> Result<T, SyntaxError> {
    let arena = Arena::new();
    let root = parse_source_file_despite_warnings(&arena, readable, LanguageMode::Swift5)
        .map_err(|error| error.at(source))?;
    let result = read(&File::new(path, source, root, formatter));
    if arena.has_broken_tree() {
        let error = ParseError {
            offset: 0,
            message: INCOMPLETE_TREE.to_owned(),
        };
        return Err(error.at(source));
    }
    Ok(result)
}

pub(crate) fn with_line_feeds(source: &str) -> Cow<'_, str> {
    if source.contains("\r\n") {
        Cow::Owned(source.replace("\r\n", "\n"))
    } else {
        Cow::Borrowed(source)
    }
}

fn with_edits(source: &str, edits: &[Edit]) -> Option<String> {
    let mut text = String::with_capacity(source.len());
    let mut position = 0;
    for edit in edits {
        text.push_str(source.get(position..edit.start)?);
        text.push_str(&edit.text);
        position = edit.end;
    }
    text.push_str(source.get(position..)?);
    Some(text)
}

fn without_overlaps(mut edits: Vec<Edit>) -> Vec<Edit> {
    edits.sort_by(|a, b| (a.start, a.end, &a.text).cmp(&(b.start, b.end, &b.text)));
    edits.dedup_by(|a, b| (a.start, a.end, &a.text) == (b.start, b.end, &b.text));
    loop {
        let overlapping: FxHashSet<Location> = edits
            .array_windows()
            .filter(|[previous, next]| next.start < previous.end)
            .map(|[_, next]| next.location)
            .collect();
        if overlapping.is_empty() {
            return edits;
        }
        edits.retain(|edit| !overlapping.contains(&edit.location));
    }
}

fn with_valid_edits(file: &File<'_>, source: &str, policy: Policy, edits: Vec<Edit>) -> String {
    let edits = without_overlaps(edits);
    if edits.is_empty() {
        return source.to_owned();
    }
    let valid_text = |edits: &[Edit]| {
        let text = with_edits(source, edits)?;
        let is_valid = with_file(file.path, &text, file.written.formatter(), |after| {
            policy.keeps_meaning(file.root.raw(), after.root.raw(), edits)
        });
        is_valid.unwrap_or(false).then_some(text)
    };
    if let Some(text) = valid_text(&edits) {
        return text;
    }
    let mut locations: Vec<_> = edits.iter().map(|edit| edit.location).collect();
    locations.sort_unstable();
    locations.dedup();
    let valid: FxHashSet<Location> = valid_locations(&locations, &|locations| {
        let edits = edits_at(&edits, |location| {
            locations.binary_search(&location).is_ok()
        });
        valid_text(&edits).is_some()
    })
    .into_iter()
    .collect();
    let edits = edits_at(&edits, |location| valid.contains(&location));
    valid_text(&edits).unwrap_or_else(|| source.to_owned())
}

fn valid_locations(
    locations: &[Location],
    is_valid: &impl Fn(&[Location]) -> bool,
) -> Vec<Location> {
    if is_valid(locations) {
        return locations.to_vec();
    }
    if locations.len() < 2 {
        return Vec::new();
    }
    let (first, second) = locations.split_at(locations.len().div_euclid(2));
    [
        valid_locations(first, is_valid),
        valid_locations(second, is_valid),
    ]
    .concat()
}

fn edits_at(edits: &[Edit], is_wanted: impl Fn(Location) -> bool) -> Vec<Edit> {
    edits
        .iter()
        .filter(|edit| is_wanted(edit.location))
        .cloned()
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn linted(rule: &str, options: &str, source: &str) -> Vec<Violation> {
        lint(Path::new("a.swift"), source, &configuration(rule, options))
            .expect("the source is valid")
    }

    pub fn findings(rule: &str, options: &str, source: &str) -> Vec<String> {
        linted(rule, options, source)
            .into_iter()
            .map(|violation| {
                let Location { line, character } = violation.location;
                character.map_or_else(
                    || line.to_string(),
                    |character| format!("{line}:{character}"),
                )
            })
            .collect()
    }

    #[test]
    fn code_the_compiler_accepts_with_a_warning_is_linted() {
        for source in [
            "let a\u{a0}= 1 as! Int\n",
            "let a = 1 as! Int // \0\n",
            "\u{feff}#!/usr/bin/env swift\nlet a = 1 as! Int\n",
        ] {
            assert_eq!(findings("force_cast", "{}", source).len(), 1, "{source:?}");
        }
    }

    #[test]
    fn a_function_type_right_after_an_attribute_is_linted() {
        for declaration in [
            "let a: @MainActor() -> Bool",
            "let a: @MainActor(Int, Int) async throws -> Void",
            "let a: (@MainActor() -> (b: Int?, c: Int?))?",
            "func a(b: @escaping @MainActor([Int]) -> Void) {}",
        ] {
            let source = format!("{declaration}\nlet d = 1 as! Int\n");
            assert_eq!(findings("force_cast", "{}", &source), ["2:11"], "{source}");
        }
        let source = "let a = B<@MainActor() -> Void>(1 as! Int)\n";
        assert_eq!(findings("force_cast", "{}", source), ["1:35"]);
    }

    #[test]
    fn the_branch_of_another_compiler_is_not_linted() {
        let source =
            "#if compiler(>=99)\nlet a = <new syntax> as! Int\n#else\nlet a = 1 as! Int\n#endif\n";
        assert_eq!(findings("force_cast", "{}", source), ["4:11"]);
    }

    #[test]
    fn the_lines_around_a_skipped_branch_are_linted() {
        let source = "#if compiler(>=99)\nlet a = <new syntax>  \n#else  \n#endif";
        let found = |rule| findings(rule, "{}", source);
        assert_eq!(found("trailing_whitespace"), ["3:6"]);
        assert_eq!(found("trailing_newline"), ["4"]);
    }

    #[test]
    fn a_skipped_branch_counts_as_use() {
        let source = "#if compiler(>=99)\nclass A: B { let q = <new x> }\n#endif\nextension A { override func f() {} }\n";
        assert!(findings("override_in_extension", "{}", source).is_empty());
        let branch = "#if compiler(>=99)\nlet a = <new b as! Int>\n#endif\n";
        let source = format!("func f(b: Int) {{\n{branch}}}\n");
        assert!(findings("unused_parameter", "{}", &source).is_empty());
        let source =
            format!("// swiftlint:disable force_cast\n{branch}// swiftlint:enable force_cast\n");
        let rules = "force_cast, superfluous_disable_command";
        let config = Configuration::from_yaml(&format!("only_rules: [{rules}]\n"));
        let found = lint(
            Path::new("a.swift"),
            &source,
            &config.expect("a valid configuration"),
        );
        assert_eq!(found, Ok(Vec::new()));
    }

    #[test]
    fn only_the_edits_that_break_the_code_are_left_out() {
        let edit = |start: usize, end: usize, text: &str, line| Edit {
            location: Location {
                line,
                character: None,
            },
            start,
            end,
            text: text.to_owned(),
        };
        let edits = vec![
            edit(4, 5, "b", 1),
            edit(8, 9, "(", 2),
            edit(8, 9, "2", 3),
            edit(14, 15, "d", 4),
        ];
        let source = "let a = 1\nlet c = 1\n";
        let policy = fix_safety::policy("legacy_constructor");
        let formatter = Formatter::new(&default_settings);
        let fixed = with_file(Path::new("a.swift"), source, &formatter, |file| {
            with_valid_edits(file, source, policy, edits)
        });
        assert_eq!(fixed, Ok("let b = 1\nlet d = 1\n".to_owned()));
    }

    pub fn fixed(rule: &str, options: &str, source: &str) -> String {
        fix(Path::new("a.swift"), source, &configuration(rule, options))
            .expect("the source is valid")
    }

    fn configuration(rule: &str, options: &str) -> Configuration {
        let options = options.replace('\n', "\n  ");
        let text = format!("only_rules: [{rule}]\n{rule}:\n  {options}");
        Configuration::from_yaml(&text).expect("the configuration is valid")
    }
}
pub mod views;
