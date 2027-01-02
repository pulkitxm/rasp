use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::str::FromStr as _;

use super::dialect::{self, Choice, Hash, Sign, Signs};
use super::fixed::{BYTE_ORDER_MARK, Use};
use anyhow::{Result, anyhow, bail};
use hashbrown::HashMap;
use sqruff_lib::core::config::{ConfigLoader, FluffConfig, Value};
use sqruff_lib::utils::reflow::config::LinePositionConfig;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::SyntaxKind;

pub(super) type Settings = HashMap<String, Value>;

const GUESS: &str = "rasp_chose_the_dialect";
const MORE: &str = "rasp_reads_more";
const COVERS: &str = "rasp_covers_what_it_cannot_read";
const NO_DIALECT_IS_SET: &str = "rasp_found_no_dialect";
const NO_HASH_COMMENTS: &str = "rasp_found_no_comments_with_a_hash";
const POSTGRES_IS_POSSIBLE: &str = "rasp_found_signs_of_postgres";
const SHOWS_MYSQL: &str = "rasp_found_clear_signs_of_mysql";
const SHOWN: &str = "rasp_found_a_sign_of";
const AT_PARAMETERS: &str = "rasp_reads_at_parameters";
const CLICKHOUSE: &str = "rasp_may_read_clickhouse";

struct Misfire {
    dialect: DialectKind,
    names: [&'static str; 3],
}

const MISFIRES: &[Misfire] = &[
    Misfire {
        dialect: DialectKind::Oracle,
        names: ["RF01", "references.from", "references"],
    },
    Misfire {
        dialect: DialectKind::Clickhouse,
        names: ["CP03", "capitalisation.functions", "capitalisation"],
    },
    Misfire {
        dialect: DialectKind::Clickhouse,
        names: ["CP05", "capitalisation.types", "capitalisation"],
    },
    Misfire {
        dialect: DialectKind::Sqlite,
        names: ["AM02", "ambiguous.union", "ambiguous"],
    },
];

fn needs_a_home() -> Result<()> {
    let set = ["HOME", "USERPROFILE"].map(|name| Some((name, std::env::var_os(name)?)));
    match set.into_iter().flatten().next() {
        Some((name, folder)) if folder.is_empty() => Err(anyhow!(
            "the environment variable {name} is empty, so the settings of sqruff cannot be looked up; set it to your home folder, or unset it"
        )),
        _ => Ok(()),
    }
}

pub(super) fn settings(path: &Path) -> Result<Settings> {
    needs_a_home()?;
    let loaded = rasp_write::once_let_go(path, || {
        let loaded = ConfigLoader.try_load_config_up_to_path(dunce::simplified(path), None, false);
        let refused = loaded.as_ref().err();
        let refused = refused.and_then(|error| rasp_write::refusal_in_text(&error.value));
        refused.map_or(Ok(loaded), Err)
    })?;
    let mut settings = loaded.map_err(|error| anyhow!("{}", error.value))?;
    check(&settings)?;
    if !sets_dialect(&settings) {
        let configured = dialect::configured(path)?;
        let written = dialect::of_sqlfluff(path);
        let found = if configured.is_some() {
            let first = written.ok().flatten();
            let first = first.filter(|written| written.is_in_a_file_of_sqruff);
            first.map(|written| written.dialect).or(configured)
        } else {
            written?.map(|written| written.dialect)
        };
        if let Some(dialect) = found {
            set_dialect(&mut settings, dialect);
        }
    }
    Ok(settings)
}

pub(super) fn sorted(settings: &Settings) -> BTreeMap<&str, String> {
    let written = |value: &Value| match value {
        Value::Map(section) => format!("{:?}", sorted(section)),
        value => format!("{value:?}"),
    };
    let settings = settings.iter();
    settings
        .map(|(key, value)| (key.as_str(), written(value)))
        .collect()
}

pub(crate) fn digest(settings: &Settings) -> u128 {
    let mut text = String::new();
    describe_map(settings, &mut text);
    twox_hash::XxHash3_128::oneshot(text.as_bytes())
}

fn describe_map(map: &Settings, text: &mut String) {
    let mut entries: Vec<_> = map.iter().collect();
    entries.sort_unstable_by_key(|(name, _)| *name);
    text.push('{');
    for (name, value) in entries {
        _ = write!(text, "{name:?}:");
        describe(value, text);
    }
    text.push('}');
}

fn describe(value: &Value, text: &mut String) {
    match value {
        Value::Map(map) => describe_map(map, text),
        Value::Array(values) => {
            text.push('[');
            for value in values {
                describe(value, text);
            }
            text.push(']');
        }
        value => _ = write!(text, "{value:?},"),
    }
}

pub(super) fn sets_dialect(settings: &Settings) -> bool {
    core(settings, "dialect").is_some_and(|dialect| !dialect.is_none())
}

pub(super) fn sets_templater(settings: &Settings) -> bool {
    core(settings, "templater").is_some_and(|templater| !templater.is_none())
}

pub(super) fn reads_postgres(settings: &Settings) -> bool {
    let dialect = core(settings, "dialect").and_then(Value::as_string);
    dialect == Some(DialectKind::Postgres.as_ref())
}

pub(super) fn with_at_parameters(settings: Settings) -> Settings {
    marked(settings, AT_PARAMETERS, true)
}

pub(super) fn has_at_parameters(config: &FluffConfig) -> bool {
    core(&config.raw, AT_PARAMETERS).is_some()
}

pub(super) fn set_dialect(settings: &mut Settings, dialect: DialectKind) {
    let core = settings
        .entry("core".to_owned())
        .or_insert_with(|| Value::Map(Settings::new()));
    if let Value::Map(core) = core {
        drop(core.insert("dialect".to_owned(), Value::String(dialect.as_ref().into())));
    }
}

pub(super) fn choose_dialect(settings: Settings, dialect: DialectKind) -> Settings {
    guess_dialect(settings, dialect, false)
}

pub(super) fn guess_dialect(
    mut settings: Settings,
    dialect: DialectKind,
    only_the_parser_chose: bool,
) -> Settings {
    set_dialect(&mut settings, dialect);
    marked(settings, GUESS, only_the_parser_chose)
}

pub(super) fn guess(settings: Settings, choice: &Choice) -> Settings {
    let only_the_parser_chose = choice.sign == Sign::Parser;
    guess_dialect(settings, choice.dialect, only_the_parser_chose)
}

pub(super) fn without_a_dialect(settings: Settings, may_be_wrong: bool) -> Settings {
    let settings = marked(settings, NO_DIALECT_IS_SET, true);
    if may_be_wrong {
        marked(settings, GUESS, false)
    } else {
        settings
    }
}

pub(super) fn with_signs(mut settings: Settings, signs: &Signs, used_for: Use) -> Settings {
    settings = with_shown(settings, signs.shown);
    let found = [
        (
            NO_HASH_COMMENTS,
            dialect::has_no_comments_with_a_hash(signs),
        ),
        (SHOWS_MYSQL, signs.shows_mysql),
        (POSTGRES_IS_POSSIBLE, dialect::may_be_postgres(signs)),
        (
            CLICKHOUSE,
            used_for == Use::Fix && dialect::may_be_clickhouse(signs),
        ),
    ];
    for (mark, is_found) in found {
        if is_found {
            settings = marked(settings, mark, true);
        }
    }
    settings
}

pub(super) fn with_shown(settings: Settings, shown: Option<DialectKind>) -> Settings {
    match shown {
        Some(shown) => noted(settings, SHOWN, Value::String(shown.as_ref().into())),
        None => settings,
    }
}

fn marked(settings: Settings, mark: &str, value: bool) -> Settings {
    noted(settings, mark, Value::Bool(value))
}

fn noted(mut settings: Settings, name: &str, value: Value) -> Settings {
    let core = settings
        .entry("core".to_owned())
        .or_insert_with(|| Value::Map(Settings::new()));
    if let Value::Map(core) = core {
        drop(core.insert(name.to_owned(), value));
    }
    settings
}

pub(super) fn may_be_clickhouse(config: &FluffConfig) -> bool {
    config.dialect_kind() == DialectKind::Clickhouse || core(&config.raw, CLICKHOUSE).is_some()
}

pub(super) fn has_no_comments_with_a_hash(config: &FluffConfig) -> bool {
    core(&config.raw, NO_HASH_COMMENTS).is_some()
}

pub(super) fn hash(config: &FluffConfig) -> Hash {
    if has_no_comments_with_a_hash(config) {
        Hash::StartsNoComment
    } else if core(&config.raw, SHOWS_MYSQL).is_some() {
        Hash::StartsAComment
    } else {
        Hash::Unknown
    }
}

pub(super) fn may_be_postgres(config: &FluffConfig) -> bool {
    core(&config.raw, POSTGRES_IS_POSSIBLE).is_some()
}

pub(super) fn shown(config: &FluffConfig) -> Option<DialectKind> {
    let shown = core(&config.raw, SHOWN)?.as_string()?;
    DialectKind::from_str(shown).ok()
}

pub(super) fn has_no_dialect(config: &FluffConfig) -> bool {
    core(&config.raw, NO_DIALECT_IS_SET).is_some()
}

pub(super) fn read_more(settings: Settings) -> Settings {
    marked(settings, MORE, true)
}

pub(super) fn reads_more(config: &FluffConfig) -> bool {
    core(&config.raw, MORE).is_some()
}

pub(super) fn with_covers(settings: Settings) -> Settings {
    marked(read_more(settings), COVERS, true)
}

pub(super) fn covers(config: &FluffConfig) -> bool {
    core(&config.raw, COVERS).is_some()
}

pub(super) fn is_guess(config: &FluffConfig) -> bool {
    core(&config.raw, GUESS).is_some()
}

pub(super) fn only_the_parser_chose(config: &FluffConfig) -> bool {
    core(&config.raw, GUESS).and_then(Value::as_bool) == Some(true)
}

pub(super) fn misfires(rule: &str, choice: &Choice, settings: &Settings, text: &str) -> bool {
    let is_shown = choice.sign != Sign::Parser;
    if choice.dialect == DialectKind::Clickhouse && !is_shown {
        return false;
    }
    let is_of = |misfire: &&Misfire| misfire.dialect == choice.dialect && misfire.names[0] == rule;
    let Some(misfire) = MISFIRES.iter().find(is_of) else {
        return false;
    };
    let names = |rules: &str| {
        rules
            .split(',')
            .any(|name| misfire.names.contains(&name.trim()))
    };
    let is_named = core(settings, "rules").is_some_and(|rules| match rules {
        Value::Array(rules) => rules.iter().filter_map(Value::as_string).any(names),
        rules => rules.as_string().is_some_and(names),
    });
    let is_asked_for_in_the_file =
        directives(text).any(|directive| option_of(directive, "rules").is_some_and(names));
    !is_named && !is_asked_for_in_the_file
}

pub(super) fn names_dialect(text: &str) -> bool {
    directives(text).any(|directive| option_of(directive, "dialect").is_some())
}

fn option_of<'a>(directive: &'a str, option: &str) -> Option<&'a str> {
    let mut parts = directive.split(':').map(str::trim);
    let first = parts.next()?;
    let name = if first == "core" {
        parts.next()?
    } else {
        first
    };
    let value = parts.next()?;
    (name == option && parts.next().is_none()).then_some(value)
}

pub(super) fn core<'a>(settings: &'a Settings, key: &str) -> Option<&'a Value> {
    settings.get("core")?.as_map()?.get(key)
}

const STARTS: &[&str] = &["-- sqlfluff:", "-- sqruff:"];

fn directives(text: &str) -> impl Iterator<Item = &str> {
    let text = text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text);
    text.lines().filter_map(|line| {
        STARTS
            .iter()
            .find_map(|start| line.trim().strip_prefix(start))
    })
}

pub(super) fn has_inline(text: &str) -> bool {
    STARTS
        .iter()
        .any(|start| memchr::memmem::find(text.as_bytes(), start.as_bytes()).is_some())
        && directives(text).next().is_some()
}

pub(super) fn with_inline(settings: Settings, text: &str) -> Result<FluffConfig> {
    let mut config = FluffConfig::new(settings, None, None);
    for directive in directives(text) {
        let mut path: Vec<_> = directive.split(':').map(str::trim).collect();
        let value = path.pop().unwrap_or_default();
        if path.len() == 1 {
            path.insert(0, "core");
        }
        let Some((last, sections)) = path.split_last() else {
            continue;
        };
        let mut known = Some(&config.raw);
        for section in sections {
            known = match known.and_then(|known| known.get(*section)) {
                Some(Value::Map(map)) => Some(map),
                None => None,
                Some(_) => bail!("the config of sqruff has no section {section:?}: {directive}"),
            };
        }
        if let Some(Value::Map(_)) = known.and_then(|known| known.get(*last)) {
            bail!("the config of sqruff has a section {last:?}, not a value: {directive}");
        }
        let value: Value = value
            .parse()
            .map_err(|()| anyhow!("the config of sqruff has an invalid value: {directive}"))?;
        let mut nested = Settings::from([((*last).to_owned(), value)]);
        for section in sections.iter().rev() {
            nested = Settings::from([((*section).to_owned(), Value::Map(nested))]);
        }
        check(&nested)?;
        config
            .process_inline_config(&format!("-- sqlfluff:{directive}"))
            .map_err(|error| anyhow!("{}", error.value))?;
    }
    Ok(config)
}

struct Expected {
    key: &'static str,
    what: &'static str,
    fits: fn(&Value) -> bool,
}

fn is_list(value: &Value) -> bool {
    match value {
        Value::None | Value::String(_) => true,
        Value::Array(values) => values.iter().all(|value| value.as_string().is_some()),
        _ => false,
    }
}

fn is_one_of(value: &Value, names: &[&str]) -> bool {
    value
        .as_string()
        .is_some_and(|value| names.contains(&value))
}

const CORE: &[Expected] = &[
    Expected {
        key: "dialect",
        what: "a dialect",
        fits: |value| match value {
            Value::None => true,
            Value::String(name) => DialectKind::from_str(name).is_ok(),
            _ => false,
        },
    },
    Expected {
        key: "rules",
        what: "a list",
        fits: is_list,
    },
    Expected {
        key: "exclude_rules",
        what: "a list",
        fits: is_list,
    },
    Expected {
        key: "warnings",
        what: "a list",
        fits: is_list,
    },
    Expected {
        key: "ignore",
        what: "a list",
        fits: is_list,
    },
    Expected {
        key: "max_line_length",
        what: "a whole number",
        fits: |value| value.as_int().is_some(),
    },
];

const INDENTATION: &[Expected] = &[
    Expected {
        key: "tab_space_size",
        what: "a whole number from 0 to 1000",
        fits: |value| {
            value
                .as_int()
                .is_some_and(|size| (0..=1000).contains(&size))
        },
    },
    Expected {
        key: "indent_unit",
        what: "space or tab",
        fits: |value| is_one_of(value, &["space", "tab"]),
    },
    Expected {
        key: "trailing_comments",
        what: "before or after",
        fits: |value| is_one_of(value, &["before", "after"]),
    },
    Expected {
        key: "implicit_indents",
        what: "forbid, allow or require",
        fits: |value| {
            value.as_bool().is_some() || is_one_of(value, &["forbid", "allow", "require"])
        },
    },
    Expected {
        key: "ignore_comment_lines",
        what: "True or False",
        fits: is_switch,
    },
];

const LAYOUT: &[Expected] = &[
    Expected {
        key: "spacing_before",
        what: "a kind of spacing",
        fits: is_spacing,
    },
    Expected {
        key: "spacing_after",
        what: "a kind of spacing",
        fits: is_spacing,
    },
    Expected {
        key: "spacing_within",
        what: "a kind of spacing",
        fits: is_spacing,
    },
    Expected {
        key: "line_position",
        what: "leading, trailing or alone",
        fits: |value| {
            value
                .as_string()
                .is_some_and(|value| value.parse::<LinePositionConfig>().is_ok())
        },
    },
    Expected {
        key: "keyword_line_position",
        what: "leading, trailing or alone",
        fits: |value| {
            let place = value.as_string().and_then(|value| value.split(':').next());
            place.is_some_and(|place| ["leading", "trailing", "alone", "strict"].contains(&place))
        },
    },
    Expected {
        key: "keyword_line_position_exclusions",
        what: "a list of types",
        fits: |value| value.as_string().is_some(),
    },
    Expected {
        key: "align_within",
        what: "a type",
        fits: |value| value.as_string().is_some_and(is_type),
    },
    Expected {
        key: "align_scope",
        what: "a type",
        fits: |value| value.as_string().is_some_and(is_type),
    },
    Expected {
        key: "alignment_coordinate_space",
        what: "source or templated",
        fits: |value| is_one_of(value, &["source", "templated"]),
    },
];

fn is_switch(value: &Value) -> bool {
    value.as_bool().is_some()
}

const fn option(key: &'static str, what: &'static str, fits: fn(&Value) -> bool) -> Expected {
    Expected { key, what, fits }
}

const fn switch(key: &'static str) -> Expected {
    option(key, "True or False", is_switch)
}

const fn word(key: &'static str) -> Expected {
    option(key, "a word", |value| value.as_string().is_some())
}

fn are_patterns(value: &Value) -> bool {
    (is_list(value) || is_switch(value))
        && value.as_array().unwrap_or_default().iter().all(|pattern| {
            pattern
                .as_string()
                .is_some_and(|pattern| regex::Regex::new(pattern).is_ok())
        })
}

const fn word_or_none(key: &'static str) -> Expected {
    option(key, "a word or None", |value| {
        matches!(value, Value::None | Value::String(_))
    })
}

const OPTIONS_OF_ALL_RULES: &[Expected] =
    &[switch("allow_scalar"), word("single_table_references")];

const OPTIONS_OF_SPECIAL_CHARS: &[Expected] = &[word("quoted_identifiers_policy")];

const OPTIONS_OF_RULES: &[Expected] = &[
    switch("allow_space_in_identifier"),
    switch("case_sensitive"),
    switch("force_enable"),
    switch("ignore_comment_clauses"),
    switch("ignore_comment_lines"),
    switch("multiline_newline"),
    switch("prefer_count_0"),
    switch("prefer_count_1"),
    switch("prefer_quoted_identifiers"),
    switch("prefer_quoted_keywords"),
    switch("require_final_semicolon"),
    word("alias_case_check"),
    word("capitalisation_policy"),
    word("extended_capitalisation_policy"),
    word_or_none("quoted_identifiers_policy"),
    word("select_clause_trailing_comma"),
    word_or_none("single_table_references"),
    word("single_target_policy"),
    word("unquoted_identifiers_policy"),
    word("wildcard_policy"),
    option("ignore_words", "a list of words", |value| {
        is_list(value) || is_switch(value)
    }),
    option(
        "ignore_words_regex",
        "a list of regular expressions",
        are_patterns,
    ),
    option("additional_allowed_characters", "characters", |value| {
        matches!(value, Value::None | Value::String(_))
    }),
    option("aliasing", "explicit or implicit", |value| {
        is_one_of(value, &["explicit", "implicit"])
    }),
    option("forbid_subquery_in", "join, from or both", |value| {
        is_one_of(value, &["join", "from", "both"])
    }),
    option(
        "group_by_and_order_by_style",
        "consistent, implicit or explicit",
        |value| is_one_of(value, &["consistent", "implicit", "explicit"]),
    ),
    option(
        "preferred_quoted_literal_style",
        "consistent, single_quotes or double_quotes",
        |value| is_one_of(value, &["consistent", "single_quotes", "double_quotes"]),
    ),
    option(
        "preferred_type_casting_style",
        "consistent, shorthand, cast or convert",
        |value| is_one_of(value, &["consistent", "shorthand", "cast", "convert"]),
    ),
];

fn is_type(name: &str) -> bool {
    name.parse::<SyntaxKind>().is_ok()
}

fn is_spacing(value: &Value) -> bool {
    let Some(value) = value.as_string() else {
        return false;
    };
    let Some(align) = value.strip_prefix("align") else {
        return ["single", "touch", "touch:inline", "single:inline", "any"].contains(&value);
    };
    if align.is_empty() {
        return true;
    }
    let parts: Vec<_> = align.split(':').skip(1).collect();
    !parts.is_empty()
        && parts.iter().take(3).all(|name| is_type(name))
        && parts
            .get(3)
            .is_none_or(|space| ["source", "templated"].contains(space))
}

fn section<'a>(settings: &'a Settings, name: &str) -> Result<Option<&'a Settings>> {
    match settings.get(name) {
        None => Ok(None),
        Some(Value::Map(map)) => Ok(Some(map)),
        Some(_) => bail!("the config of sqruff has a value where the section {name:?} belongs"),
    }
}

fn check_keys(name: &str, found: &Settings, expected: &[Expected]) -> Result<()> {
    for Expected { key, what, fits } in expected {
        if let Some(value) = found.get(*key)
            && !fits(value)
        {
            let value = match value {
                Value::String(text) => format!("{text:?}"),
                Value::Int(number) => number.to_string(),
                Value::Float(number) => number.to_string(),
                Value::Bool(true) => "True".to_owned(),
                Value::Bool(false) => "False".to_owned(),
                Value::None => "None".to_owned(),
                Value::Array(_) => "a list".to_owned(),
                Value::Map(_) => "a section".to_owned(),
            };
            if *key == "dialect" {
                bail!("the config of sqruff names the unknown dialect {value}");
            }
            bail!("the config of sqruff sets {key} in {name} to {value}, but it takes {what}");
        }
    }
    Ok(())
}

pub(super) fn check(settings: &Settings) -> Result<()> {
    if let Some(core) = section(settings, "core")? {
        check_keys("sqruff", core, CORE)?;
    }
    if let Some(indentation) = section(settings, "indentation")? {
        check_keys("indentation", indentation, INDENTATION)?;
    }
    if let Some(layout) = section(settings, "layout")?
        && let Some(types) = section(layout, "type")?
    {
        for name in types.keys() {
            if !is_type(name) {
                bail!("the config of sqruff has a layout for the unknown type {name:?}");
            }
            if let Some(layout) = section(types, name)? {
                check_keys(name, layout, LAYOUT)?;
            }
        }
    }
    if let Some(rules) = section(settings, "rules")? {
        check_keys("rules", rules, OPTIONS_OF_ALL_RULES)?;
        for (rule, options) in rules {
            let Some(options) = options.as_map().filter(|_| rule.contains('.')) else {
                continue;
            };
            check_keys(rule, options, OPTIONS_OF_RULES)?;
            if rule == "references.special_chars" {
                check_keys(rule, options, OPTIONS_OF_SPECIAL_CHARS)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqruff_lib::core::config::FluffConfig;

    use super::{Settings, Value, describe};

    fn described(names: impl Iterator<Item = i32>) -> String {
        let nested: Settings = names
            .map(|name| (name.to_string(), Value::Int(name)))
            .collect();
        let mut text = String::new();
        describe(&Value::Array(vec![Value::Map(nested)]), &mut text);
        text
    }

    #[test]
    fn settings_are_described_in_one_order() {
        assert_eq!(described(0..50), described((0..50).rev()));
        assert_ne!(described(0..50), described(0..49));
    }

    #[test]
    fn the_defaults_of_sqruff_are_accepted() {
        let defaults = FluffConfig::from_kwargs(None, None, None);
        super::check(&defaults.raw).unwrap();
    }
}
