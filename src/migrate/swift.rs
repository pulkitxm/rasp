use anyhow::Result;
use rasp_swift::format::config::{
    Configuration, FileScopedAccessLevel, Indent, MultilineStringReflowBehavior,
    MultilineTrailingCommaBehavior, is_rule, rule_names,
};
use rasp_swift::format::lint::is_reporting;
use toml::{Table, Value};

use super::own::{Move, Proof};
use super::{Files, Removal, Source};
use crate::tools::SwiftFormat;

const CONFIG: &str = ".swift-format";

pub(super) fn moves(files: &Files) -> Result<Vec<Move>> {
    let path = files.path(CONFIG);
    let Some(text) = files.read(&path)? else {
        return Ok(Vec::new());
    };
    let mut source = Source::new(CONFIG, "[fmt.swift] in rasp.toml");
    source.removal = Some(Removal::Files(vec![path]));
    let (table, rules) = match Configuration::from_json(&text) {
        Ok(config) => moved(&config, &mut source),
        Err(error) => {
            source.lost(CONFIG, format!("it cannot be read: {error}"));
            (Table::new(), Table::new())
        }
    };
    let native =
        (!rules.is_empty()).then(|| Table::from_iter([("rules".to_owned(), Value::Table(rules))]));
    Ok(vec![Move {
        source,
        path: &["fmt", "swift"],
        beside: &[],
        table,
        native,
        proof: Proof::Swift,
        is_draft: false,
    }])
}

fn moved(config: &Configuration, source: &mut Source) -> (Table, Table) {
    let mut table = layout(config);
    table.extend(behavior(config));
    indentation(config, &mut table, source);
    let is_on = |rule: &str| config.rules.get(rule) == Some(&true);
    let defaults = Configuration::default().rules;
    let differs = |rule: &&str| defaults.get(*rule) != Some(&is_on(rule));
    let changed: Table = rule_names()
        .filter(|rule| !is_reporting(rule))
        .filter(differs)
        .map(|rule| (rule.to_owned(), Value::Boolean(is_on(rule))))
        .collect();
    let reported: Table = rule_names()
        .filter(|rule| is_reporting(rule) && is_on(rule))
        .map(|rule| (format!("swift-format/{rule}"), Value::from("warn")))
        .collect();
    for rule in config.rules.keys() {
        if !defaults.contains_key(rule) {
            source.dropped(
                format!("rules.{rule}"),
                "swift-format has no such rule, so rasp ignored it before",
            );
        }
    }
    for key in table.keys() {
        source.imported(key.as_str());
    }
    for rule in changed.keys() {
        source.imported(format!("rules.{rule}"));
    }
    if !reported.is_empty() {
        source.imported(format!(
            "{} that only report into [rules]",
            crate::style::plural(reported.len(), "rule")
        ));
    }
    if !changed.is_empty() {
        drop(table.insert("rules".to_owned(), Value::Table(changed)));
    }
    if table.is_empty() {
        drop(table.insert("print_width".to_owned(), count(config.line_length)));
        source.imported("print_width");
    }
    if !is_same(&table, config) {
        source.lost(CONFIG, "[fmt.swift] cannot say all of it");
    }
    (table, reported)
}

fn count(number: usize) -> Value {
    Value::Integer(i64::try_from(number).unwrap_or(i64::MAX))
}

fn indentation(config: &Configuration, table: &mut Table, source: &mut Source) {
    let defaults = Configuration::default();
    match config.indentation {
        Indent::Spaces(width) => {
            if config.indentation != defaults.indentation {
                drop(table.insert("tab_width".to_owned(), count(width)));
            }
            if config.tab_width != defaults.tab_width && config.tab_width != width {
                source.dropped(
                    "tabWidth",
                    "the code is indented with spaces, and a tab in a comment counts as one level",
                );
            }
        }
        Indent::Tabs(tabs) => {
            drop(table.insert("use_tabs".to_owned(), Value::Boolean(true)));
            if config.tab_width != defaults.tab_width {
                drop(table.insert("tab_width".to_owned(), count(config.tab_width)));
            }
            if tabs != 1 {
                source.lost("indentation", "rasp indents each level with one tab");
            }
        }
    }
}

fn layout(config: &Configuration) -> Table {
    let defaults = Configuration::default();
    let counts = [
        ("print_width", config.line_length, defaults.line_length),
        (
            "maximum_blank_lines",
            config.maximum_blank_lines,
            defaults.maximum_blank_lines,
        ),
        (
            "spaces_before_end_of_line_comments",
            config.spaces_before_end_of_line_comments,
            defaults.spaces_before_end_of_line_comments,
        ),
    ];
    let own = flags(config);
    let usual = flags(&defaults);
    counts
        .into_iter()
        .filter(|(_, own, usual)| own != usual)
        .map(|(key, own, _)| (key.to_owned(), count(own)))
        .chain(
            own.into_iter()
                .zip(usual)
                .filter(|(own, usual)| own != usual)
                .map(|((key, own), _)| (key.to_owned(), Value::Boolean(own))),
        )
        .collect()
}

const fn flags(config: &Configuration) -> [(&'static str, bool); 12] {
    [
        (
            "respects_existing_line_breaks",
            config.respects_existing_line_breaks,
        ),
        (
            "line_break_before_control_flow_keywords",
            config.line_break_before_control_flow_keywords,
        ),
        (
            "line_break_before_each_argument",
            config.line_break_before_each_argument,
        ),
        (
            "line_break_before_each_generic_requirement",
            config.line_break_before_each_generic_requirement,
        ),
        (
            "line_break_between_declaration_attributes",
            config.line_break_between_declaration_attributes,
        ),
        (
            "line_break_around_multiline_expression_chain_components",
            config.line_break_around_multiline_expression_chain_components,
        ),
        (
            "prioritize_keeping_function_output_together",
            config.prioritize_keeping_function_output_together,
        ),
        (
            "indent_conditional_compilation_blocks",
            config.indent_conditional_compilation_blocks,
        ),
        (
            "indent_switch_case_labels",
            config.indent_switch_case_labels,
        ),
        ("indent_blank_lines", config.indent_blank_lines),
        (
            "spaces_around_range_formation_operators",
            config.spaces_around_range_formation_operators,
        ),
        (
            "multi_element_collection_trailing_commas",
            config.multi_element_collection_trailing_commas,
        ),
    ]
}

fn behavior(config: &Configuration) -> Table {
    let defaults = Configuration::default();
    let mut table = Table::new();
    if config.multiline_trailing_comma_behavior != defaults.multiline_trailing_comma_behavior {
        let value = match config.multiline_trailing_comma_behavior {
            MultilineTrailingCommaBehavior::AlwaysUsed => "always_used",
            MultilineTrailingCommaBehavior::NeverUsed => "never_used",
            MultilineTrailingCommaBehavior::KeptAsWritten => "kept_as_written",
        };
        drop(table.insert("multiline_trailing_comma_behavior".to_owned(), value.into()));
    }
    if config.reflow_multiline_string_literals != defaults.reflow_multiline_string_literals {
        let value = match config.reflow_multiline_string_literals {
            MultilineStringReflowBehavior::Never => "never",
            MultilineStringReflowBehavior::OnlyLinesOverLength => "only_lines_over_length",
            MultilineStringReflowBehavior::Always => "always",
        };
        drop(table.insert("reflow_multiline_string_literals".to_owned(), value.into()));
    }
    if config.file_scoped_declaration_privacy != defaults.file_scoped_declaration_privacy {
        let level = match config.file_scoped_declaration_privacy {
            FileScopedAccessLevel::Private => "private",
            FileScopedAccessLevel::Fileprivate => "fileprivate",
        };
        let own = Table::from_iter([("access_level".to_owned(), level.into())]);
        drop(table.insert(
            "file_scoped_declaration_privacy".to_owned(),
            Value::Table(own),
        ));
    }
    let functions = &config.no_assignment_in_expressions_allowed_functions;
    if *functions != defaults.no_assignment_in_expressions_allowed_functions {
        let functions = functions.iter().cloned().map(Value::String).collect();
        let own = Table::from_iter([("allowed_functions".to_owned(), Value::Array(functions))]);
        drop(table.insert("no_assignment_in_expressions".to_owned(), Value::Table(own)));
    }
    let imports = [
        (
            "include_conditional_imports",
            config.ordered_imports.include_conditional_imports,
            defaults.ordered_imports.include_conditional_imports,
        ),
        (
            "should_group_imports",
            config.ordered_imports.should_group_imports,
            defaults.ordered_imports.should_group_imports,
        ),
    ];
    let imports: Table = imports
        .into_iter()
        .filter(|(_, own, usual)| own != usual)
        .map(|(key, own, _)| (key.to_owned(), Value::Boolean(own)))
        .collect();
    if !imports.is_empty() {
        drop(table.insert("ordered_imports".to_owned(), Value::Table(imports)));
    }
    table
}

fn is_same(table: &Table, config: &Configuration) -> bool {
    let Ok(written) = Value::Table(table.clone()).try_into::<SwiftFormat>() else {
        return false;
    };
    let mut written = written.configuration();
    let mut wanted = config.clone();
    if matches!(wanted.indentation, Indent::Spaces(_)) {
        wanted.tab_width = written.tab_width;
    }
    for config in [&mut written, &mut wanted] {
        config
            .rules
            .retain(|rule, is_on| *is_on && !is_reporting(rule));
    }
    wanted.rules.retain(|rule, _| is_rule(rule));
    written == wanted
}
