use sqruff_lib::core::rules::LintResult;
use sqruff_lib::core::rules::context::RuleContext;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::SyntaxKind;
use sqruff_lib_core::parser::segments::ErasedSegment;

use super::withheld::folds_case;

const ROWS_OF_A_TRIGGER: [&str; 2] = ["NEW", "OLD"];

fn parts_around(context: &RuleContext<'_>, part: &ErasedSegment) -> Vec<ErasedSegment> {
    let steps = context.segment.path_to(part).into_iter();
    let mut around = context.parent_stack.clone();
    around.push(context.segment.clone());
    around.extend(steps.map(|step| step.segment));
    around
}

fn child(segment: &ErasedSegment, kind: SyntaxKind) -> Option<&ErasedSegment> {
    segment.segments().iter().find(|part| part.is_type(kind))
}

fn names_of(reference: &ErasedSegment) -> Vec<ErasedSegment> {
    let mut words = reference.get_raw_segments();
    words.retain(|word| word.is_code() && word.raw() != ".");
    words
}

fn is_quoted(name: &str) -> bool {
    name.starts_with(['"', '`', '['])
}

fn folded(name: &str, dialect: DialectKind) -> String {
    if is_quoted(name) {
        return name.trim_matches(['"', '`', '[', ']']).to_owned();
    }
    match dialect {
        DialectKind::Oracle | DialectKind::Snowflake | DialectKind::Db2 | DialectKind::Exasol => {
            name.to_uppercase()
        }
        _ => name.to_lowercase(),
    }
}

fn is_same(one: &str, other: &str, dialect: DialectKind) -> bool {
    let (one, other) = (folded(one, dialect), folded(other, dialect));
    one == other || (!folds_case(dialect) && one.eq_ignore_ascii_case(&other))
}

fn has_source(
    from: &ErasedSegment,
    is_inside: bool,
    names: &[ErasedSegment],
    dialect: DialectKind,
) -> bool {
    from.segments().iter().any(|part| match part.get_type() {
        SyntaxKind::Bracketed => has_source(part, true, names, dialect),
        SyntaxKind::FromExpression | SyntaxKind::JoinClause => {
            has_source(part, is_inside, names, dialect)
        }
        SyntaxKind::FromExpressionElement if is_inside => {
            let table = || {
                let table = child(part, SyntaxKind::TableExpression)?;
                child(table, SyntaxKind::TableReference).map(names_of)
            };
            let source: Vec<_> = child(part, SyntaxKind::AliasExpression).map_or_else(
                || table().into_iter().flatten().collect(),
                |alias| names_of(alias).pop().into_iter().collect(),
            );
            let mut pairs = source.iter().rev().zip(names.iter().rev());
            source.len() >= names.len()
                && !names.is_empty()
                && pairs.all(|(one, other)| is_same(one.raw(), other.raw(), dialect))
        }
        _ => false,
    })
}

fn creates_a_rule(statement: &ErasedSegment) -> bool {
    let is = |word: &ErasedSegment, name: &str| word.raw().eq_ignore_ascii_case(name);
    let opens = |word: &&ErasedSegment| {
        !word.is_code()
            || ["CREATE", "OR", "REPLACE"]
                .iter()
                .any(|name| is(word, name))
    };
    let mut words = statement.segments().iter().skip_while(opens);
    statement.is_type(SyntaxKind::Statement) && words.next().is_some_and(|word| is(word, "RULE"))
}

fn is_a_call(reference: &ErasedSegment) -> bool {
    if !reference.is_type(SyntaxKind::ColumnReference) {
        return false;
    }
    let words = reference.get_raw_segments();
    let mut words = words.iter().filter(|word| word.is_code());
    words.nth(1).is_some_and(|word| word.raw() == "(")
}

fn reports(result: &LintResult, reference: &ErasedSegment) -> bool {
    let start = format!("LintResult(Reference '{}' refers to ", reference.raw());
    format!("{result:?}").starts_with(&start)
}

fn is_known(context: &RuleContext<'_>, result: &LintResult, anchor: &ErasedSegment) -> bool {
    let around = parts_around(context, anchor);
    let mut calls = around.iter().filter(|part| is_a_call(part));
    if calls.any(|call| reports(result, call)) {
        return true;
    }
    let Some(reference) = around.last() else {
        return false;
    };
    let mut names = names_of(reference);
    names.truncate(names.len().saturating_sub(1));
    let is_a_row = names.len() == 1
        && ROWS_OF_A_TRIGGER
            .iter()
            .any(|row| anchor.raw().eq_ignore_ascii_case(row));
    around.iter().any(|part| {
        (is_a_row && (part.is_type(SyntaxKind::CreateTriggerStatement) || creates_a_rule(part)))
            || child(part, SyntaxKind::FromClause)
                .is_some_and(|from| has_source(from, false, &names, context.dialect.name()))
    })
}

fn follows_a_keyword(context: &RuleContext<'_>, _: &LintResult, alias: &ErasedSegment) -> bool {
    let is = |segment: &ErasedSegment, name: &str| segment.raw().eq_ignore_ascii_case(name);
    let has_as = |alias: &ErasedSegment| alias.segments().iter().any(|word| is(word, "AS"));
    let is_ansi = context.dialect.name() == DialectKind::Ansi;
    let is_keyword = |table: &ErasedSegment| is(table, "LATERAL") || is_ansi && is(table, "ONLY");
    parts_around(context, alias).iter().any(|part| {
        part.is_type(SyntaxKind::FromExpressionElement)
            && child(part, SyntaxKind::TableExpression).is_some_and(is_keyword)
            && !child(part, SyntaxKind::AliasExpression).is_some_and(has_as)
    })
}

pub(super) fn keep_true(code: &str, results: &mut Vec<LintResult>, context: &RuleContext<'_>) {
    let is_false = match code {
        "RF01" => is_known,
        "AL01" | "AL05" => follows_a_keyword,
        _ => return,
    };
    results.retain(|result| {
        let anchor = result.anchor.as_ref();
        !anchor.is_some_and(|anchor| is_false(context, result, anchor))
    });
}
