use std::path::Path;

use anyhow::{Result, anyhow};
use hashbrown::HashMap;
use sqruff_lib::core::config::{ConfigLoader, Value};
use sqruff_lib::utils::reflow::config::LinePositionConfig;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::SyntaxKind;

use crate::tools::WrongSetting;

const WIDEST_TAB: i32 = 1000;
const SPACINGS: [&str; 5] = ["touch", "touch:inline", "single", "single:inline", "any"];

pub(super) fn check_files(path: &Path) -> Result<()> {
    let raw = ConfigLoader
        .try_load_config_up_to_path(path, None, false)
        .map_err(|error| anyhow!("{}", error.value))?;
    check_section(&mut Vec::new(), &raw)
}

pub(super) fn check_text(text: &str) -> Result<()> {
    for line in text.lines().map(str::trim) {
        let Some(directive) = line
            .strip_prefix("-- sqlfluff:")
            .or_else(|| line.strip_prefix("-- sqruff:"))
        else {
            continue;
        };
        let mut names: Vec<&str> = directive.split(':').map(str::trim).collect();
        let Some(value) = names.pop().and_then(|value| value.parse::<Value>().ok()) else {
            continue;
        };
        match names.as_slice() {
            [] => {}
            [name] => check(&["core", name], &value)?,
            names => check(names, &value)?,
        }
    }
    Ok(())
}

fn check_section<'v>(names: &mut Vec<&'v str>, section: &'v HashMap<String, Value>) -> Result<()> {
    for (name, value) in section {
        names.push(name);
        if let Value::Map(inner) = value {
            check_section(names, inner)?;
        } else {
            check(names, value)?;
        }
        _ = names.pop();
    }
    Ok(())
}

fn check(names: &[&str], value: &Value) -> Result<()> {
    let Some(wanted) = wanted(names, value) else {
        return Ok(());
    };
    let names = names.strip_prefix(&["core"]).unwrap_or(names).join(":");
    let reason = written(value).map_or_else(
        || format!("the sqruff setting `{names}` has a value of a wrong kind: write {wanted}"),
        |value| format!("the sqruff setting `{names}` cannot be `{value}`: write {wanted}"),
    );
    Err(WrongSetting(reason).into())
}

fn written(value: &Value) -> Option<String> {
    Some(match value {
        Value::Int(value) => value.to_string(),
        Value::Bool(value) => value.to_string(),
        Value::Float(value) => value.to_string(),
        Value::String(value) => value.to_string(),
        Value::None => "none".to_owned(),
        Value::Map(_) | Value::Array(_) => return None,
    })
}

fn wanted(names: &[&str], value: &Value) -> Option<&'static str> {
    let text = value.as_string();
    let one_of = |choices: &[&str]| text.is_some_and(|text| choices.contains(&text));
    let (fits, wanted) = match names {
        ["core", "dialect"] => (
            text.is_none_or(|text| text.parse::<DialectKind>().is_ok()),
            "the name of a dialect, such as `ansi`",
        ),
        ["core", "rules" | "exclude_rules" | "ignore" | "warnings"] => (
            value.is_none() || text.is_some() || holds_texts(value),
            "names with commas between them, or `none`",
        ),
        ["core", "sql_file_exts"] => (
            value.as_array().is_some_and(|all| all.iter().all(is_text)),
            "file endings with commas between them, such as `.sql,.ddl`",
        ),
        ["core", "max_line_length"] => (value.as_int().is_some(), "a whole number"),
        ["indentation", "tab_space_size"] => (
            value
                .as_int()
                .is_some_and(|size| (0..=WIDEST_TAB).contains(&size)),
            "a whole number from 0 to 1000",
        ),
        ["indentation", "indent_unit"] => (one_of(&["space", "tab"]), "`space` or `tab`"),
        ["indentation", "trailing_comments"] => {
            (one_of(&["before", "after"]), "`before` or `after`")
        }
        ["indentation", "ignore_comment_lines"]
        | [
            "rules",
            "layout.long_lines",
            "ignore_comment_lines" | "ignore_comment_clauses",
        ]
        | ["rules", "references.from", "force_enable"] => {
            (value.as_bool().is_some(), "`true` or `false`")
        }
        ["rules", _, "ignore_words"] => (
            value.is_none() || value.as_array().is_some_and(|all| all.iter().all(is_text)),
            "words with commas between them, or `none`",
        ),
        ["rules", _, "ignore_words_regex"] => (
            value.is_none()
                || value.as_array().is_some_and(|all| {
                    all.iter().all(|one| {
                        one.as_string()
                            .is_some_and(|one| regex::Regex::new(one).is_ok())
                    })
                }),
            "regular expressions with commas between them, or `none`",
        ),
        ["rules", "unquoted_identifiers_policy"]
        | [
            "rules",
            _,
            "capitalisation_policy"
            | "extended_capitalisation_policy"
            | "alias_case_check"
            | "select_clause_trailing_comma",
        ] => (text.is_some(), "one of the names in the rule's description"),
        [
            "rules",
            "ambiguous.column_references",
            "group_by_and_order_by_style",
        ] => (
            one_of(&["consistent", "explicit", "implicit"]),
            "`consistent`, `explicit` or `implicit`",
        ),
        ["rules", "aliasing.table" | "aliasing.column", "aliasing"] => (
            one_of(&["explicit", "implicit"]),
            "`explicit` or `implicit`",
        ),
        ["layout", "type"] | ["layout", "type", _] => (
            false,
            "`layout:type:PART:OPTION`, with a value for the option",
        ),
        ["layout", "type", part, ..] if part.parse::<SyntaxKind>().is_err() => (
            false,
            "the name of a part of a statement, such as `comma`, after `layout:type`",
        ),
        ["layout", "type", _, option] => return wanted_layout(option, text),
        _ => return None,
    };
    (!fits).then_some(wanted)
}

fn wanted_layout(option: &str, text: Option<&str>) -> Option<&'static str> {
    let is_part = |text: &str| text.parse::<SyntaxKind>().is_ok();
    let (fits, wanted) = match option {
        "spacing_before" | "spacing_after" | "spacing_within" => (
            text.is_some_and(|text| {
                SPACINGS.contains(&text) || text == "align" || aligns(text, is_part)
            }),
            "`touch`, `single`, `any`, `touch:inline`, `single:inline` or `align`",
        ),
        "line_position" => (
            text.is_some_and(|text| text.parse::<LinePositionConfig>().is_ok()),
            "`leading`, `trailing` or `alone`, and after it `:strict` if needed",
        ),
        "keyword_line_position" => (text.is_some(), "`leading`, `trailing` or `alone`"),
        "keyword_line_position_exclusions" => {
            (text.is_some(), "names of clauses with commas between them")
        }
        "align_within" | "align_scope" => (
            text.is_some_and(is_part),
            "the name of a part of a statement, such as `select_clause`",
        ),
        "alignment_coordinate_space" => (
            matches!(text, Some("source" | "templated")),
            "`source` or `templated`",
        ),
        _ => return None,
    };
    (!fits).then_some(wanted)
}

fn aligns(text: &str, is_part: impl Fn(&str) -> bool) -> bool {
    let mut names = text.split(':');
    let aligned = names.next().is_some_and(|name| name.starts_with("align"));
    let part = names.next().is_some_and(&is_part);
    let inside = names.next().is_none_or(&is_part) && names.next().is_none_or(&is_part);
    aligned
        && part
        && inside
        && names
            .next()
            .is_none_or(|space| matches!(space, "source" | "templated"))
}

fn is_text(value: &Value) -> bool {
    value.as_string().is_some()
}

fn holds_texts(value: &Value) -> bool {
    matches!(value, Value::Array(all) if all.iter().all(is_text))
}

#[cfg(test)]
mod tests {
    use sqruff_lib::core::config::FluffConfig;

    use super::*;

    #[test]
    fn accepts_every_default() {
        check_section(&mut Vec::new(), &FluffConfig::default().raw).unwrap();
    }

    #[test]
    fn accepts_what_sqruff_can_read_and_refuses_what_would_crash_it() {
        for (good, setting) in [
            (true, "dialect:postgres"),
            (true, "max_line_length:-1"),
            (true, "rules:none"),
            (true, "layout:type:comma:line_position:leading:x"),
            (true, "layout:type:comma:spacing_before:any"),
            (true, "rules:capitalisation.keywords:ignore_words:a,b"),
            (true, "rules:capitalisation.keywords:ignore_words_regex:^a"),
            (true, "no:such:option:1"),
            (true, "x"),
            (false, "dialect:x"),
            (false, "rules:1"),
            (false, "sql_file_exts:1"),
            (false, "max_line_length:wide"),
            (false, "indentation:tab_space_size:-1"),
            (false, "indentation:indent_unit:tabs"),
            (false, "layout:type:comma:x"),
            (false, "layout:type:nothing:line_position:alone"),
            (false, "layout:type:comma:line_position:x"),
            (false, "layout:type:comma:spacing_before:x"),
            (false, "layout:type:comma:align_scope:x"),
            (false, "rules:capitalisation.keywords:ignore_words:1"),
            (false, "rules:capitalisation.keywords:ignore_words_regex:("),
            (false, "rules:aliasing.column:aliasing:x"),
            (false, "rules:references.from:force_enable:1"),
        ] {
            let result = check_text(&format!("select 1\n-- sqlfluff:{setting}\n"));
            assert_eq!(result.is_ok(), good, "{setting}: {result:?}");
        }
        assert_eq!(
            check_text("-- sqruff:indentation:indent_unit:tabs")
                .unwrap_err()
                .to_string(),
            "the sqruff setting `indentation:indent_unit` cannot be `tabs`: write `space` or `tab`"
        );
    }

    #[test]
    fn reads_the_ways_to_align() {
        let is_part = |text: &str| text.parse::<SyntaxKind>().is_ok();
        assert!(aligns("align:alias_expression", is_part));
        assert!(aligns(
            "align:alias_expression:select_clause:bracketed:source",
            is_part
        ));
        assert!(!aligns("align:nothing", is_part));
        assert!(!aligns("align:alias_expression:nothing", is_part));
    }
}
