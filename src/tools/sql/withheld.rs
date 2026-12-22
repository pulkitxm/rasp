use hashbrown::HashMap;
use sqruff_lib::core::rules::LintResult;
use sqruff_lib::core::rules::context::RuleContext;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::lint_fix::LintFix;
use sqruff_lib_core::parser::segments::ErasedSegment;

use super::guard::{Keywords, TYPES};
use super::lexer::NESTED_TYPES;

const CHANGE_RESULTS: &[&str] = &[
    "AL07", "CV05", "CV12", "RF03", "ST05", "ST06", "ST07", "TQ02",
];

const BIGQUERY_FUNCTIONS: &[&str] = &[
    "ABS",
    "ANY_VALUE",
    "APPROX_COUNT_DISTINCT",
    "ARRAY_AGG",
    "ARRAY_CONCAT",
    "ARRAY_LENGTH",
    "ARRAY_TO_STRING",
    "AVG",
    "CAST",
    "CEIL",
    "COALESCE",
    "CONCAT",
    "COUNT",
    "COUNTIF",
    "CURRENT_DATE",
    "CURRENT_DATETIME",
    "CURRENT_TIMESTAMP",
    "DATE",
    "DATETIME",
    "DATE_ADD",
    "DATE_DIFF",
    "DATE_SUB",
    "DATE_TRUNC",
    "DENSE_RANK",
    "ENDS_WITH",
    "EXTRACT",
    "FIRST_VALUE",
    "FLOOR",
    "FORMAT",
    "FORMAT_DATE",
    "FORMAT_TIMESTAMP",
    "GENERATE_ARRAY",
    "GENERATE_DATE_ARRAY",
    "GENERATE_UUID",
    "GREATEST",
    "IF",
    "IFNULL",
    "JSON_EXTRACT",
    "JSON_EXTRACT_SCALAR",
    "JSON_QUERY",
    "JSON_VALUE",
    "LAG",
    "LAST_VALUE",
    "LEAD",
    "LEAST",
    "LENGTH",
    "LOGICAL_AND",
    "LOGICAL_OR",
    "LOWER",
    "MAX",
    "MIN",
    "MOD",
    "NTILE",
    "NULLIF",
    "PARSE_DATE",
    "PARSE_JSON",
    "PARSE_TIMESTAMP",
    "PERCENTILE_CONT",
    "RANK",
    "REGEXP_CONTAINS",
    "REGEXP_EXTRACT",
    "REGEXP_REPLACE",
    "REPLACE",
    "ROUND",
    "ROW_NUMBER",
    "SAFE_CAST",
    "SAFE_DIVIDE",
    "SPLIT",
    "STARTS_WITH",
    "STDDEV",
    "STRING_AGG",
    "STRPOS",
    "STRUCT",
    "SUBSTR",
    "SUM",
    "TIMESTAMP",
    "TIMESTAMP_ADD",
    "TIMESTAMP_DIFF",
    "TIMESTAMP_MILLIS",
    "TIMESTAMP_SUB",
    "TIMESTAMP_TRUNC",
    "TO_JSON_STRING",
    "TRIM",
    "UNNEST",
    "UPPER",
];

pub(super) const fn folds_names(dialect: DialectKind) -> bool {
    matches!(
        dialect,
        DialectKind::Ansi
            | DialectKind::Postgres
            | DialectKind::Greenplum
            | DialectKind::Materialize
            | DialectKind::Redshift
            | DialectKind::Oracle
            | DialectKind::Snowflake
            | DialectKind::Db2
            | DialectKind::Exasol
            | DialectKind::Trino
            | DialectKind::Athena
            | DialectKind::Hive
            | DialectKind::Impala
    )
}

pub(super) fn never_changes_case(code: &str, dialect: DialectKind) -> bool {
    match code {
        "CP02" => !folds_names(dialect),
        "CP03" | "CP05" => dialect == DialectKind::Clickhouse,
        _ => false,
    }
}

pub(super) fn withhold(
    code: &str,
    results: &mut Vec<LintResult>,
    context: &RuleContext<'_>,
    words: &mut WordsOfStatement,
) {
    if results.iter().all(|result| result.fixes.is_empty()) {
        return;
    }
    let dialect = context.dialect.name();
    let segment = &context.segment;
    let raw = segment.raw();
    let all = CHANGE_RESULTS.contains(&code)
        || never_changes_case(code, dialect)
        || match code {
            "AL09" => dialect == DialectKind::Clickhouse || names_its_output(context, words),
            "CP02" => {
                !raw.is_ascii()
                    || segment.is_type(SyntaxKind::PropertiesNakedIdentifier)
                    || (dialect == DialectKind::Oracle && is_deep_reference(context))
            }
            "CP03" => {
                dialect == DialectKind::Bigquery
                    && !BIGQUERY_FUNCTIONS.contains(&raw.to_uppercase().as_str())
            }
            "CP05" => {
                raw.contains('[') && dialect == DialectKind::Tsql
                    || (!folds_names(dialect) && !is_known_type(raw))
            }
            "CV02" => dialect == DialectKind::Oracle,
            "CV10" => context.parent_stack.iter().any(|parent| {
                parent.is_type(SyntaxKind::AddFileStatement)
                    || parent.is_type(SyntaxKind::AddJarStatement)
            }),
            "CV11" => is_subscripted(context),
            "RF06" => is_part_of_an_account(context) || is_a_word_of_the_language(context),
            "ST08" => is_a_row_or_a_query(segment),
            _ => false,
        };
    if all {
        for result in results.iter_mut() {
            result.fixes.clear();
        }
        return;
    }
    match code {
        "AL05" => {
            let elements = segment.recursive_crawl(
                &SyntaxSet::single(SyntaxKind::FromExpressionElement),
                true,
                &SyntaxSet::EMPTY,
                false,
            );
            let output = names_its_output(context, words);
            let words = words.of(context);
            for result in results.iter_mut() {
                let needed = output
                    || result.fixes.iter().any(|fix| {
                        matches!(fix, LintFix::Delete { anchor } if is_alias_needed(anchor, &elements, words))
                    });
                if needed {
                    result.fixes.clear();
                }
            }
        }
        "RF06" | "ST02" => {
            for result in results.iter_mut() {
                let unsafe_fix = result.fixes.iter().any(|fix| {
                    if code == "RF06" {
                        fix.anchor().raw().starts_with('\'')
                    } else {
                        adds_a_not(fix)
                    }
                });
                if unsafe_fix {
                    result.fixes.clear();
                }
            }
        }
        _ => {}
    }
}

#[derive(Debug, Default)]
pub(super) struct WordsOfStatement(Option<(u32, HashMap<String, usize>)>);

impl WordsOfStatement {
    fn of(&mut self, context: &RuleContext<'_>) -> &HashMap<String, usize> {
        let statement = context
            .parent_stack
            .iter()
            .find(|parent| parent.is_type(SyntaxKind::Statement))
            .or_else(|| context.parent_stack.first())
            .unwrap_or(&context.segment);
        let known = match self.0.take() {
            Some(known) if known.0 == statement.id() => known,
            _ => (statement.id(), words_of(statement)),
        };
        &self.0.insert(known).1
    }
}

fn words_of(statement: &ErasedSegment) -> HashMap<String, usize> {
    let mut words: HashMap<String, usize> = HashMap::new();
    for token in statement.get_raw_segments() {
        let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
        for word in token.raw().split(|letter| !is_word(letter)) {
            if !word.is_empty() {
                *words.entry(word.to_uppercase()).or_default() += 1;
            }
        }
    }
    words
}

fn names_its_output(context: &RuleContext<'_>, words: &mut WordsOfStatement) -> bool {
    let words = words.of(context);
    words.contains_key("FOR") && (words.contains_key("XML") || words.contains_key("JSON"))
}

fn is_alias_needed(
    alias: &ErasedSegment,
    elements: &[ErasedSegment],
    words: &HashMap<String, usize>,
) -> bool {
    let is_word = |letter: char| letter.is_alphanumeric() || letter == '_';
    let used_elsewhere = alias
        .raw()
        .split(|letter| !is_word(letter))
        .filter(|word| !word.is_empty() && !word.eq_ignore_ascii_case("as"))
        .any(|word| {
            words
                .get(&word.to_uppercase())
                .is_none_or(|count| *count > 1)
        });
    let computed = elements
        .iter()
        .filter(|element| {
            element
                .segments()
                .iter()
                .any(|part| part.id() == alias.id())
        })
        .any(|element| element.raw().contains('('));
    used_elsewhere || computed || is_join_word(alias)
}

const JOIN_WORDS: &[&str] = &[
    "ALL",
    "ANTI",
    "ANY",
    "ASOF",
    "GLOBAL",
    "LOCAL",
    "PASTE",
    "POSITIONAL",
    "SEMI",
];

pub(super) fn is_join_word(alias: &ErasedSegment) -> bool {
    alias.is_type(SyntaxKind::AliasExpression)
        && JOIN_WORDS
            .iter()
            .any(|word| alias.raw().trim().eq_ignore_ascii_case(word))
}

fn is_deep_reference(context: &RuleContext<'_>) -> bool {
    context
        .parent_stack
        .last()
        .is_some_and(|parent| parent.raw().matches('.').count() > 1)
}

fn is_known_type(raw: &str) -> bool {
    raw.split(|letter: char| !(letter.is_alphanumeric() || letter == '_'))
        .filter(|word| !word.is_empty() && !word.bytes().all(|byte| byte.is_ascii_digit()))
        .all(|word| {
            TYPES
                .iter()
                .chain(NESTED_TYPES)
                .any(|name| word.eq_ignore_ascii_case(name))
        })
}

fn next_code<'a>(context: &'a RuleContext<'_>) -> Option<&'a ErasedSegment> {
    context.parent_stack.last().and_then(|parent| {
        parent
            .segments()
            .iter()
            .skip_while(|part| part.id() != context.segment.id())
            .skip(1)
            .find(|part| !part.is_meta() && !part.raw().trim().is_empty())
    })
}

pub(super) fn is_called(context: &RuleContext<'_>) -> bool {
    next_code(context).is_some_and(|part| part.raw().starts_with('('))
}

fn is_subscripted(context: &RuleContext<'_>) -> bool {
    next_code(context).is_some_and(|part| part.raw().starts_with(['[', '.', ':']))
}

fn is_part_of_an_account(context: &RuleContext<'_>) -> bool {
    context.parent_stack.last().is_some_and(|parent| {
        parent.segments().windows(2).any(|pair| match pair {
            [left, right] => {
                (left.id() == context.segment.id() && right.raw().starts_with('@'))
                    || (right.id() == context.segment.id() && left.raw().ends_with('@'))
            }
            _ => false,
        })
    })
}

fn is_a_word_of_the_language(context: &RuleContext<'_>) -> bool {
    let quotes: &[char] = &['"', '`', '[', ']'];
    Keywords::new(context.dialect).contain(context.segment.raw().trim_matches(quotes))
}

fn is_a_row_or_a_query(clause: &ErasedSegment) -> bool {
    let first = clause
        .segments()
        .iter()
        .find(|part| part.is_type(SyntaxKind::SelectClauseElement))
        .unwrap_or(clause);
    first.raw().contains(',')
        || first
            .get_raw_segments()
            .iter()
            .any(|token| token.raw().eq_ignore_ascii_case("select"))
}

fn adds_a_not(fix: &LintFix) -> bool {
    let (LintFix::Replace { edit, .. }
    | LintFix::CreateBefore { edit, .. }
    | LintFix::CreateAfter { edit, .. }) = fix
    else {
        return false;
    };
    edit.iter()
        .any(|part| part.raw().trim().eq_ignore_ascii_case("not"))
}
