use std::path::Path;
use std::sync::LazyLock;

use anyhow::{Result, anyhow};
use hashbrown::{HashMap, HashSet};
use sqruff_lib::core::config::{ConfigLoader, FluffConfig, Value};
use sqruff_lib::utils::reflow::config::LinePositionConfig;
use sqruff_lib::utils::reflow::rebreak::LinePosition;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::SyntaxKind;
use strum::IntoEnumIterator as _;

use crate::tools::WrongSetting;

static PARTS: LazyLock<HashSet<&str>> =
    LazyLock::new(|| SyntaxKind::iter().map(|part| part.as_str()).collect());
static DEFAULTS: LazyLock<FluffConfig> = LazyLock::new(FluffConfig::default);

const WIDEST_TAB: i32 = 1000;
const SHARED: [Shared; 3] = [
    Shared {
        rule: "capitalisation.identifiers",
        option: "unquoted_identifiers_policy",
        own_wins: true,
    },
    Shared {
        rule: "references.consistent",
        option: "single_table_references",
        own_wins: true,
    },
    Shared {
        rule: "aliasing.expression",
        option: "allow_scalar",
        own_wins: false,
    },
];

struct Shared {
    rule: &'static str,
    option: &'static str,
    own_wins: bool,
}

const SPACINGS: [&str; 5] = ["touch", "touch:inline", "single", "single:inline", "any"];

pub(super) type Raw = HashMap<String, Value>;

pub(super) fn read(path: &Path) -> Result<Raw> {
    ConfigLoader
        .try_load_config_up_to_path(path, None, false)
        .map_err(|error| anyhow!("{}", error.value))
}

pub(super) fn check_files(path: &Path) -> Result<()> {
    let raw = read(path)?;
    check_section(&mut Vec::new(), &raw)?;
    let parts = raw
        .get("layout")
        .and_then(|layout| layout.as_map()?.get("type")?.as_map());
    for (part, options) in parts.into_iter().flatten() {
        check_alignment(part, |option| {
            options
                .as_map()
                .and_then(|options| options.get(option))
                .or_else(|| layout_option(&DEFAULTS.raw, part, option))
        })?;
    }
    Ok(())
}

fn layout_option<'c>(raw: &'c Raw, part: &str, option: &str) -> Option<&'c Value> {
    let parts = raw.get("layout")?.as_map()?.get("type")?.as_map()?;
    parts.get(part)?.as_map()?.get(option)
}

fn check_alignment<'v>(part: &str, get: impl Fn(&str) -> Option<&'v Value>) -> Result<()> {
    let aligned = ["spacing_before", "spacing_after", "spacing_within"]
        .iter()
        .any(|option| get(option).and_then(Value::as_string) == Some("align"));
    if !aligned {
        return Ok(());
    }
    for option in ["align_within", "align_scope", "alignment_coordinate_space"] {
        if let Some(value) = get(option) {
            let wanted = wanted_alignment(option, value.as_string());
            refuse_unless(&["layout", "type", part, option], value, wanted)?;
        }
    }
    Ok(())
}

pub(super) fn check_text(config: &FluffConfig, text: &str) -> Result<()> {
    let mut raw = config.raw.clone();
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
            [] | ["dialect"] => {}
            [name] => check(&["core", name], &value)?,
            names => check(names, &value)?,
        }
        let part = match names.as_slice() {
            ["layout", "type", part, _] => Some(*part),
            _ => None,
        };
        if names.len() == 1 {
            names.insert(0, "core");
        }
        set(&mut raw, &names, value)?;
        if let Some(part) = part {
            check_alignment(part, |option| layout_option(&raw, part, option))?;
        }
    }
    Ok(())
}

fn set(raw: &mut Raw, names: &[&str], value: Value) -> Result<()> {
    let Some((option, sections)) = names.split_last() else {
        return Ok(());
    };
    let mut section = raw;
    for (index, name) in sections.iter().enumerate() {
        let inner = section
            .entry((*name).to_owned())
            .or_insert_with(|| Value::Map(HashMap::new()))
            .as_map_mut();
        let Some(inner) = inner else {
            let known = sections.get(..=index).unwrap_or_default().join(":");
            return Err(WrongSetting(format!(
                "the sqruff setting `{known}` takes one value without `:` in a file: write `-- sqlfluff:{known}:VALUE`"
            ))
            .into());
        };
        section = inner;
    }
    drop(section.insert((*option).to_owned(), value));
    Ok(())
}

fn check_section<'v>(names: &mut Vec<&'v str>, section: &'v Raw) -> Result<()> {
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
    refuse_unless(names, value, wanted(names, value))
}

fn refuse_unless(names: &[&str], value: &Value, wanted: Option<&str>) -> Result<()> {
    let Some(wanted) = wanted else {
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
        ["indentation", "ignore_comment_lines"] => (value.as_bool().is_some(), "`true` or `false`"),
        ["layout", "type"] | ["layout", "type", _] => (
            false,
            "`layout:type:PART:OPTION`, with a value for the option",
        ),
        ["layout", "type", part, ..] if !is_part(part) => (
            false,
            "the name of a part of a statement, such as `comma`, after `layout:type`",
        ),
        ["layout", "type", _, option] => return wanted_layout(option, text),
        _ => return None,
    };
    (!fits).then_some(wanted)
}

pub(super) fn check_rules(config: &FluffConfig) -> Result<()> {
    let Some(rules) = config.raw.get("rules").and_then(Value::as_map) else {
        return Ok(());
    };
    for name in enabled_rules(config)? {
        for (option, value) in rules
            .get(name)
            .and_then(Value::as_map)
            .into_iter()
            .flatten()
        {
            refuse_unless(
                &["rules", name, option],
                value,
                wanted_by_rule(name, option, value),
            )?;
        }
        for shared in SHARED.iter().filter(|shared| shared.rule == name) {
            let option = shared.option;
            let wins = |section: &Raw| shared.own_wins && section.contains_key(option);
            let own = rules.get(name).and_then(Value::as_map).is_some_and(wins);
            if let Some(value) = rules.get(option).filter(|_| !own) {
                refuse_unless(
                    &["rules", option],
                    value,
                    wanted_by_rule(name, option, value),
                )?;
            }
        }
    }
    Ok(())
}

fn enabled_rules(config: &FluffConfig) -> Result<Vec<&'static str>> {
    let mut plain = config.clone();
    let known = DEFAULTS.raw.get("rules").cloned().unwrap_or_default();
    drop(plain.raw.insert("rules".to_owned(), known));
    let linter = super::with_rules(&plain, false)?;
    let rules = linter.rules().map_err(|error| anyhow!("{}", error.value))?;
    Ok(rules.iter().map(|rule| rule.config_ref()).collect())
}

fn wanted_by_rule(rule: &str, option: &str, value: &Value) -> Option<&'static str> {
    let text = value.as_string();
    let one_of = |choices: &[&str]| text.is_some_and(|text| choices.contains(&text));
    let texts = || value.is_none() || value.as_array().is_some_and(|all| all.iter().all(is_text));
    let (fits, wanted) = match option {
        "force_enable"
        | "allow_scalar"
        | "ignore_comment_lines"
        | "ignore_comment_clauses"
        | "prefer_count_1"
        | "prefer_count_0"
        | "multiline_newline"
        | "require_final_semicolon"
        | "allow_space_in_identifier"
        | "prefer_quoted_identifiers"
        | "prefer_quoted_keywords"
        | "case_sensitive" => (value.as_bool().is_some(), "`true` or `false`"),
        "ignore_words" | "ignore_words_regex" if rule == "capitalisation.types" => return None,
        "ignore_words" if rule == "capitalisation.literals" => return None,
        "ignore_words" => (texts(), "words with commas between them, or `none`"),
        "ignore_words_regex" => (
            (texts() || rule == "capitalisation.literals")
                && value.as_array().into_iter().flatten().all(|one| {
                    one.as_string()
                        .is_none_or(|one| regex::Regex::new(one).is_ok())
                }),
            "regular expressions with commas between them, or `none`",
        ),
        "unquoted_identifiers_policy"
        | "capitalisation_policy"
        | "extended_capitalisation_policy"
        | "alias_case_check"
        | "select_clause_trailing_comma"
        | "wildcard_policy"
        | "single_target_policy"
        | "single_table_references" => {
            (text.is_some(), "one of the names in the rule's description")
        }
        "additional_allowed_characters" => (
            text.is_some() || value.is_none(),
            "the characters, or `none`",
        ),
        "quoted_identifiers_policy" => (
            text.is_some() || (rule == "references.keywords" && value.is_none()),
            "one of the names in the rule's description",
        ),
        "preferred_quoted_literal_style" => (
            one_of(&["consistent", "single_quotes", "double_quotes"]),
            "`consistent`, `single_quotes` or `double_quotes`",
        ),
        "preferred_type_casting_style" => (
            one_of(&["consistent", "cast", "convert", "shorthand", "none"]),
            "`consistent`, `cast`, `convert` or `shorthand`",
        ),
        "group_by_and_order_by_style" => (
            one_of(&["consistent", "explicit", "implicit"]),
            "`consistent`, `explicit` or `implicit`",
        ),
        "forbid_subquery_in" => (
            one_of(&["join", "from", "both"]),
            "`join`, `from` or `both`",
        ),
        "aliasing" => (
            one_of(&["explicit", "implicit"]),
            "`explicit` or `implicit`",
        ),
        _ => return None,
    };
    (!fits).then_some(wanted)
}

fn is_part(text: &str) -> bool {
    PARTS.contains(text)
}

fn wanted_layout(option: &str, text: Option<&str>) -> Option<&'static str> {
    let (fits, wanted) = match option {
        "spacing_before" | "spacing_after" | "spacing_within" => (
            text.is_some_and(|text| SPACINGS.contains(&text) || text == "align" || aligns(text)),
            "`touch`, `single`, `any`, `touch:inline`, `single:inline` or `align`",
        ),
        "line_position" => (
            text.is_some_and(|text| text.parse::<LinePositionConfig>().is_ok()),
            "`leading`, `trailing` or `alone`, and after it `:strict` if needed",
        ),
        "keyword_line_position" => (
            text.is_some_and(|text| {
                text.eq_ignore_ascii_case("none")
                    || text
                        .split(':')
                        .all(|position| position.parse::<LinePosition>().is_ok())
            }),
            "`leading`, `trailing` or `alone`",
        ),
        "keyword_line_position_exclusions" => {
            (text.is_some(), "names of clauses with commas between them")
        }
        _ => return None,
    };
    (!fits).then_some(wanted)
}

fn wanted_alignment(option: &str, text: Option<&str>) -> Option<&'static str> {
    let (fits, wanted) = if option == "alignment_coordinate_space" {
        (
            matches!(text, Some("source" | "templated")),
            "`source` or `templated`",
        )
    } else {
        (
            text.is_some_and(is_part),
            "the name of a part of a statement, such as `select_clause`",
        )
    };
    (!fits).then_some(wanted)
}

fn aligns(text: &str) -> bool {
    let mut names = text.split(':');
    let aligned = names.next().is_some_and(|name| name.starts_with("align"));
    let part = names.next().is_some_and(is_part);
    let inside = names.next().is_none_or(is_part) && names.next().is_none_or(is_part);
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
    use super::*;

    const SAMPLE: &str = "SELECT a.b, count(1), c :: int, CAST(d AS int) as User, 'x', \"Y\" , o.\"z\" + 1 aa\nfrom t a\nJOIN u AS o on a.id = o.id left join (select * from v) as vv using (id)\nwhere a.b in (\nselect b\nfrom c\n) and a.b <> 1 and a.c != 2 and x is Null and FALSE\n  group by 1, b having count(1) > 1 order by 1, b desc;\n\n\n\ninsert into foo select a from b -- a comment that makes this line longer than the limit of eighty\nunion select upper(a) from (select Lower(b) as c from d) as e ;\nselect a_very_long_name_of_a_column, another_very_long_name_of_a_column, and_one_more_name from tbl\n";

    thread_local! {
        static PANICS: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
    }

    fn crashes(run: impl FnOnce()) -> bool {
        static HOOK: std::sync::Once = std::sync::Once::new();
        HOOK.call_once(|| {
            let before = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| match PANICS.get() {
                Some(count) => PANICS.set(Some(count + 1)),
                None => before(info),
            }));
        });
        PANICS.set(Some(0));
        drop(std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)));
        PANICS.take().is_some_and(|count| count > 0)
    }

    fn lints(config: &FluffConfig) {
        if let Ok(linter) = crate::tools::sql::with_rules(config, false) {
            drop(linter.lint_string(SAMPLE, None, true));
        }
    }

    fn settings_of(raw: &Raw) -> Vec<Vec<String>> {
        let mut all = Vec::new();
        for (name, value) in raw {
            if let Value::Map(inner) = value {
                for mut rest in settings_of(inner) {
                    rest.insert(0, name.clone());
                    all.push(rest);
                }
            } else {
                all.push(vec![name.clone()]);
            }
        }
        all
    }

    fn judged(names: &[String], value: &str, rules: &str) -> Option<String> {
        let (option, sections) = names.split_last()?;
        let section = match sections {
            [core] if core == "core" => "sqruff".to_owned(),
            sections => format!("sqruff:{}", sections.join(":")),
        };
        let rules = if option == "rules" || rules.is_empty() {
            String::new()
        } else {
            format!("rules = {rules}\n")
        };
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(
            folder.path().join(".sqruff"),
            format!("[sqruff]\n{rules}[{section}]\n{option} = {value}\n"),
        )
        .unwrap();
        let path = folder.path().join("a.sql");
        let read = || FluffConfig::from_path(&path, None, false, None);
        let crashed = crashes(|| {
            if let Ok(config) = read() {
                lints(&config);
            }
        });
        let mut refused = None;
        let checked = crashes(|| {
            refused = check_files(&path)
                .and_then(|()| read().map_err(|error| anyhow!("{}", error.value)))
                .and_then(|config| check_rules(&config))
                .err()
                .filter(anyhow::Error::is::<WrongSetting>);
        });
        (checked || crashed != refused.is_some()).then(|| {
            format!(
                "{}={value} [{rules:?}]: crashed {crashed}, refused {refused:?}, check crashed {checked}",
                names.join(":")
            )
        })
    }

    fn judged_in_a_file(names: &[String], value: &str) -> Option<String> {
        let (option, sections) = names.split_last()?;
        let own = match sections {
            [core] if core == "core" => format!("-- sqlfluff:{option}:{value}\n"),
            _ => format!("-- sqlfluff:{}:{value}\n", names.join(":")),
        };
        let mut plain = FluffConfig::from_source("[sqruff]\nrules = all\n", None);
        let own_crashed = crashes(|| {
            let mut config = plain.clone();
            if config.process_raw_file_for_config(&own).is_ok() {
                lints(&config);
            }
        });
        let own_refused = check_text(&plain, &own)
            .and_then(|()| {
                plain
                    .process_raw_file_for_config(&own)
                    .map_err(|error| anyhow!("{}", error.value))
            })
            .and_then(|()| check_rules(&plain))
            .err()
            .filter(anyhow::Error::is::<WrongSetting>);
        (own_crashed != own_refused.is_some()).then(|| {
            format!(
                "{}={value} [inline]: crashed {own_crashed}, refused {own_refused:?}, check crashed false",
                names.join(":")
            )
        })
    }

    fn wrong_answers(values: &[&str], judge: impl Fn(&[String], &str) -> Option<String> + Sync) {
        use rayon::prelude::*;
        let settings = settings_of(&FluffConfig::default().raw);
        assert!(settings.len() > 100);
        let wrong: Vec<String> = settings
            .par_iter()
            .flat_map_iter(|names| values.iter().filter_map(|value| judge(names, value)))
            .collect();
        assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
    }

    const VALUES: [&str; 12] = [
        "1",
        "-1",
        "none",
        "true",
        "x",
        "a,b",
        "1,2",
        "0.5",
        "(",
        "leading",
        "trailing:strict",
        "touch:inline",
    ];

    #[test]
    fn refuses_the_settings_that_crash_sqruff_and_no_others() {
        wrong_answers(&["1", "x"], |names, value| judged(names, value, "all"));
    }

    #[test]
    #[ignore = "takes some minutes: run it when sqruff gets a new version"]
    fn refuses_exactly_the_settings_that_crash_sqruff() {
        wrong_answers(&VALUES, |names, value| judged(names, value, "all"));
        wrong_answers(&VALUES, judged_in_a_file);
    }

    #[test]
    fn a_setting_of_a_rule_that_is_off_does_not_matter() {
        let names = ["rules", "capitalisation.keywords", "ignore_words"].map(str::to_owned);
        assert_eq!(judged(&names, "1", "LT01"), None);
        assert_eq!(judged(&names, "1", "CP01"), None);
    }

    #[test]
    fn a_shared_setting_matters_only_where_a_rule_has_none_of_its_own() {
        for (Shared { rule, option, .. }, fine) in
            SHARED.into_iter().zip(["all", "consistent", "true"])
        {
            for own in [true, false] {
                let section = format!("[sqruff:rules:{rule}]\n{option} = {fine}\n");
                let folder = tempfile::tempdir().unwrap();
                let settings = format!(
                    "[sqruff]\nrules = {rule}\n[sqruff:rules]\n{option} = 7,8\n{}",
                    if own { &section } else { "" }
                );
                std::fs::write(folder.path().join(".sqruff"), settings).unwrap();
                let path = folder.path().join("a.sql");
                let config = FluffConfig::from_path(&path, None, false, None).unwrap();
                let crashed = crashes(|| lints(&config));
                let refused = check_rules(&config).is_err();
                assert_eq!(refused, crashed, "{rule} {option}, own {own}");
            }
        }
    }

    #[test]
    fn names_the_setting_and_what_to_write() {
        assert_eq!(
            check_text(&DEFAULTS, "-- sqruff:indentation:indent_unit:tabs")
                .unwrap_err()
                .to_string(),
            "the sqruff setting `indentation:indent_unit` cannot be `tabs`: write `space` or `tab`"
        );
        let harmless = "-- sqlfluff:dialect:postgres\n-- sqlfluff:no:such:option:1";
        check_text(&DEFAULTS, harmless).unwrap();
    }

    #[test]
    fn a_way_to_align_matters_only_where_something_is_aligned() {
        let within = "-- sqlfluff:layout:type:comma:align_within:nothing\n";
        let before = "-- sqlfluff:layout:type:comma:spacing_before:align\n";
        let mended = "-- sqlfluff:layout:type:comma:align_within:select_clause\n";
        for (lines, crashed) in [
            (vec![within], false),
            (vec![within, before], true),
            (vec![before, within], true),
            (vec![within, mended, before], false),
            (vec![before], false),
        ] {
            let text = lines.concat();
            assert_eq!(check_text(&DEFAULTS, &text).is_err(), crashed, "{text}");
            let mut config = DEFAULTS.clone();
            let read = crashes(|| drop(config.process_raw_file_for_config(&text)));
            assert_eq!(read, crashed, "{text}");
        }
        for spacing in ["align", "single"] {
            let folder = tempfile::tempdir().unwrap();
            let settings = format!(
                "[sqruff:layout:type:comma]\nalign_scope = none\nspacing_before = {spacing}\n"
            );
            std::fs::write(folder.path().join(".sqruff"), settings).unwrap();
            let path = folder.path().join("a.sql");
            let read = crashes(|| drop(FluffConfig::from_path(&path, None, false, None)));
            assert_eq!(read, spacing == "align");
            assert_eq!(check_files(&path).is_err(), read);
        }
    }

    #[test]
    fn every_part_of_a_statement_is_known_by_the_name_sqruff_reads() {
        assert!(PARTS.len() > 1000);
        assert!(PARTS.iter().all(|part| part.parse::<SyntaxKind>().is_ok()));
        assert!(!is_part("Comma") && !is_part(""));
    }

    #[test]
    fn reads_the_ways_to_align() {
        assert!(aligns("align:alias_expression"));
        assert!(aligns(
            "align:alias_expression:select_clause:bracketed:source"
        ));
        assert!(!aligns("align:nothing"));
        assert!(!aligns("align:alias_expression:nothing"));
    }
}
