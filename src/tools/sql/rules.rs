use std::cell::RefCell;
use std::sync::LazyLock;

use hashbrown::{HashMap, HashSet};
use sqruff_lib::core::config::Value;
use sqruff_lib::core::rules::context::RuleContext;
use sqruff_lib::core::rules::crawlers::Crawler;
use sqruff_lib::core::rules::{
    Erased as _, ErasedRule, LintPhase, LintResult, Rule, RuleGroups, RuleSet,
};
use sqruff_lib_core::config::ConfigOption;
use sqruff_lib_core::dialects::init::DialectKind;
use sqruff_lib_core::dialects::syntax::{SyntaxKind, SyntaxSet};
use sqruff_lib_core::lint_fix::LintFix;
use sqruff_lib_core::parser::segments::{ErasedSegment, SegmentBuilder};

use super::guard::Changes;

struct Recording {
    only_moves_text: fn(&str) -> bool,
    changes: Changes,
}

thread_local! {
    static RECORDING: RefCell<Option<Recording>> = const { RefCell::new(None) };
}

pub(super) fn start_recording(only_moves_text: fn(&str) -> bool) {
    RECORDING.set(Some(Recording {
        only_moves_text,
        changes: Changes::default(),
    }));
}

pub(super) fn take_recorded() -> Changes {
    RECORDING
        .take()
        .map_or_else(Changes::default, |recording| recording.changes)
}

fn record(code: &str, dialect: DialectKind, results: &[LintResult]) {
    RECORDING.with_borrow_mut(|recording| {
        let Some(recording) = recording
            .as_mut()
            .filter(|recording| !((recording.only_moves_text)(code) || code.starts_with("CP")))
        else {
            return;
        };
        if matches!(code, "CV01" | "ST09") {
            for operator in results
                .iter()
                .flat_map(|_| ["<>", "!=", "<=", ">=", "<", ">"])
            {
                recording.changes.remove(dialect, operator);
                recording.changes.add(dialect, operator);
            }
        }
        for fix in results.iter().flat_map(|result| &result.fixes) {
            let (removed, edit) = match fix {
                LintFix::Delete { anchor } => (Some(anchor), None),
                LintFix::Replace { anchor, edit, .. } => (Some(anchor), Some(edit)),
                LintFix::CreateBefore { edit, .. } | LintFix::CreateAfter { edit, .. } => {
                    (None, Some(edit))
                }
            };
            if let Some(removed) = removed {
                recording.changes.remove(dialect, removed.raw());
            }
            for added in edit.into_iter().flatten() {
                recording.changes.add(dialect, added.raw());
            }
        }
    });
}

pub(super) static RULES: LazyLock<RuleSet> = LazyLock::new(|| {
    sqruff_lib::rules::rules()
        .into_iter()
        .map(|rule| Guarded(rule).erased())
        .collect()
});

#[derive(Debug)]
struct Guarded(ErasedRule);

impl Rule for Guarded {
    fn load_from_config(&self, config: &HashMap<String, Value>) -> Result<ErasedRule, String> {
        Ok(Self(self.0.load_from_config(config)?).erased())
    }

    fn config_options(&self) -> Vec<ConfigOption> {
        self.0.config_options()
    }

    fn lint_phase(&self) -> LintPhase {
        self.0.lint_phase()
    }

    fn name(&self) -> &'static str {
        self.0.name()
    }

    fn config_ref(&self) -> &'static str {
        self.0.config_ref()
    }

    fn description(&self) -> &'static str {
        self.0.description()
    }

    fn long_description(&self) -> &'static str {
        self.0.long_description()
    }

    fn groups(&self) -> &'static [RuleGroups] {
        self.0.groups()
    }

    fn force_enable(&self) -> bool {
        self.0.force_enable()
    }

    fn dialect_skip(&self) -> &'static [DialectKind] {
        self.0.dialect_skip()
    }

    fn code(&self) -> &'static str {
        self.0.code()
    }

    fn is_fix_compatible(&self) -> bool {
        self.0.is_fix_compatible()
    }

    fn targets_templated(&self) -> bool {
        self.0.targets_templated()
    }

    fn crawl_behaviour(&self) -> Crawler {
        self.0.crawl_behaviour()
    }

    fn eval(&self, context: &RuleContext<'_>) -> Vec<LintResult> {
        let mut results = match self.code() {
            "CP01" if is_clickhouse_name(context) => Vec::new(),
            code if code.starts_with("AL") && is_join_word(&context.segment) => Vec::new(),
            "LT06" if !is_plain_call(&context.segment) => Vec::new(),
            "LT07" => misplaced_brackets(context),
            "LT08" => self.0.eval(&RuleContext::new(
                context.tables,
                context.dialect,
                context.config,
                without_main_query(&context.segment),
            )),
            _ => self.0.eval(context),
        };
        match self.code() {
            "LT05" => keep_comments_of_statements(&mut results, &context.segment),
            "LT09" if is_one_column_with_a_comment(&context.segment) => {
                for result in &mut results {
                    result.fixes.clear();
                }
            }
            "AL05" => keep_used_aliases(&mut results, &context.segment),
            "RF06" if is_part_of_an_account(context) => results.clear(),
            "RF06" => results.retain(|result| {
                !result
                    .fixes
                    .iter()
                    .any(|fix| fix.anchor().raw().starts_with('\''))
            }),
            "CV06" => results.retain(|result| {
                !result
                    .fixes
                    .iter()
                    .any(|fix| ends_a_client_command(fix, context))
            }),
            code if must_keep_case(code, context.dialect.name()) => {
                for result in &mut results {
                    result.fixes.clear();
                }
            }
            "CP03" if context.dialect.name() == DialectKind::Bigquery => {
                keep_names_of_own_functions(&mut results, context);
            }
            _ => {}
        }
        if results.is_empty() {
            return results;
        }
        let verbatim = verbatim_parts(context);
        results.retain(|result| {
            let anchors = result.fixes.iter().map(LintFix::anchor);
            !anchors
                .chain(&result.anchor)
                .any(|anchor| verbatim.contains(&anchor.id()))
        });
        if self.code() == "LT01" {
            let postgres = matches!(
                context.dialect.name(),
                DialectKind::Postgres
                    | DialectKind::Greenplum
                    | DialectKind::Redshift
                    | DialectKind::Materialize
                    | DialectKind::Duckdb
                    | DialectKind::Vertica
            );
            let spacing = Spacing::new(&context.segment, &results, postgres);
            results.retain(|result| !result.fixes.iter().any(|fix| spacing.changes_a_token(fix)));
        }
        record(self.code(), context.dialect.name(), &results);
        results
    }
}

pub(super) fn must_keep_case(code: &str, dialect: DialectKind) -> bool {
    match code {
        "CP02" => matches!(
            dialect,
            DialectKind::Clickhouse
                | DialectKind::Flink
                | DialectKind::Bigquery
                | DialectKind::Mysql
                | DialectKind::Mariadb
                | DialectKind::Doris
                | DialectKind::Starrocks
        ),
        "CP03" | "CP05" => dialect == DialectKind::Clickhouse,
        _ => false,
    }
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

fn is_join_word(alias: &ErasedSegment) -> bool {
    alias.is_type(SyntaxKind::AliasExpression)
        && JOIN_WORDS
            .iter()
            .any(|word| alias.raw().trim().eq_ignore_ascii_case(word))
}

fn keep_used_aliases(results: &mut Vec<LintResult>, select: &ErasedSegment) {
    if results.is_empty() {
        return;
    }
    let tokens: Vec<_> = select
        .get_raw_segments()
        .into_iter()
        .filter(|token| !token.is_meta() && !token.raw().trim().is_empty())
        .map(|token| token.raw().to_uppercase())
        .collect();
    let follows = |words: &[&str]| {
        tokens
            .windows(words.len())
            .any(|window| window.iter().zip(words).all(|(token, word)| token == word))
    };
    if follows(&["FOR", "XML"]) || follows(&["FOR", "JSON"]) {
        results.clear();
        return;
    }
    let used: HashSet<_> = tokens
        .windows(2)
        .filter(|pair| pair.last().is_some_and(|dot| dot == "."))
        .filter_map(|pair| pair.first())
        .collect();
    results.retain(|result| {
        !result.fixes.iter().any(|fix| {
            matches!(fix, LintFix::Delete { anchor }
                if is_join_word(anchor)
                    || anchor
                        .raw()
                        .split_whitespace()
                        .last()
                        .is_some_and(|name| used.contains(&name.to_uppercase())))
        })
    });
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

fn ends_a_client_command(fix: &LintFix, context: &RuleContext<'_>) -> bool {
    if !matches!(
        context.dialect.name(),
        DialectKind::Mysql | DialectKind::Mariadb | DialectKind::Doris | DialectKind::Starrocks
    ) {
        return false;
    }
    let root = context.parent_stack.first().unwrap_or(&context.segment);
    let id = fix.anchor().id();
    let tokens = root.get_raw_segments();
    let Some(place) = tokens.iter().position(|token| token.id() == id) else {
        return false;
    };
    tokens
        .iter()
        .take(place + 1)
        .rev()
        .take_while(|token| !token.is_type(SyntaxKind::Newline))
        .any(|token| token.raw().eq_ignore_ascii_case("delimiter"))
}

fn keep_names_of_own_functions(results: &mut Vec<LintResult>, context: &RuleContext<'_>) {
    if results.is_empty() {
        return;
    }
    let qualified = context
        .parent_stack
        .iter()
        .rev()
        .find(|parent| parent.is_type(SyntaxKind::FunctionName))
        .is_some_and(|name| name.raw().contains('.'));
    let root = context.parent_stack.first().unwrap_or(&context.segment);
    let own = || {
        let mut names = root
            .get_raw_segments()
            .into_iter()
            .filter(|token| !token.is_meta() && !token.raw().trim().is_empty())
            .skip_while(|token| !token.raw().eq_ignore_ascii_case("function"));
        names.any(|token| token.raw().eq_ignore_ascii_case(context.segment.raw()))
    };
    if qualified || own() {
        results.clear();
    }
}

fn is_one_column_with_a_comment(clause: &ErasedSegment) -> bool {
    let count = |kinds: &[SyntaxKind]| {
        let parts = clause.segments().iter();
        parts
            .filter(|part| kinds.contains(&part.get_type()))
            .count()
    };
    count(&[SyntaxKind::SelectClauseElement]) == 1
        && count(&[
            SyntaxKind::Comment,
            SyntaxKind::InlineComment,
            SyntaxKind::BlockComment,
        ]) > 0
}

fn keep_comments_of_statements(results: &mut [LintResult], root: &ErasedSegment) {
    let moved = |fix: &LintFix| matches!(fix, LintFix::Delete { anchor } if anchor.is_type(SyntaxKind::InlineComment));
    if !results.iter().flat_map(|result| &result.fixes).any(moved) {
        return;
    }
    let mut trailing = HashSet::new();
    let mut ended = false;
    for token in root.get_raw_segments() {
        if ended && token.is_type(SyntaxKind::InlineComment) {
            _ = trailing.insert(token.id());
        }
        if !token.raw().trim().is_empty() {
            ended = token.raw() == ";";
        }
    }
    for result in results {
        if result
            .fixes
            .iter()
            .any(|fix| moved(fix) && trailing.contains(&fix.anchor().id()))
        {
            result.fixes.clear();
        }
    }
}

fn verbatim_parts(context: &RuleContext<'_>) -> HashSet<u32> {
    let kind = match context.dialect.name() {
        DialectKind::Databricks
        | DialectKind::Sparksql
        | DialectKind::Hive
        | DialectKind::Impala => SyntaxKind::SetStatement,
        DialectKind::Exasol => SyntaxKind::ScriptContent,
        _ => return HashSet::new(),
    };
    let kinds = SyntaxSet::single(kind);
    let outer = context.parent_stack.iter().find(|part| part.is_type(kind));
    outer
        .map_or_else(
            || {
                context
                    .segment
                    .recursive_crawl(&kinds, false, &SyntaxSet::EMPTY, true)
            },
            |outer| vec![outer.clone()],
        )
        .iter()
        .flat_map(|part| part.recursive_crawl_all(false))
        .map(|part| part.id())
        .collect()
}

struct Spacing {
    tokens: Vec<ErasedSegment>,
    places: HashMap<u32, usize>,
    deleted: HashSet<u32>,
    spaced_after: HashSet<u32>,
    spaced_before: HashSet<u32>,
    postgres: bool,
}

impl Spacing {
    fn new(root: &ErasedSegment, results: &[LintResult], postgres: bool) -> Self {
        let tokens: Vec<_> = root
            .get_raw_segments()
            .into_iter()
            .filter(|token| !token.is_meta())
            .collect();
        let places = tokens
            .iter()
            .enumerate()
            .map(|(place, token)| (token.id(), place))
            .collect();
        let mut spacing = Self {
            tokens,
            places,
            deleted: HashSet::new(),
            spaced_after: HashSet::new(),
            spaced_before: HashSet::new(),
            postgres,
        };
        for fix in results.iter().flat_map(|result| &result.fixes) {
            let anchors = match fix {
                LintFix::Delete { .. } => &mut spacing.deleted,
                LintFix::CreateAfter { .. } => &mut spacing.spaced_after,
                LintFix::CreateBefore { .. } => &mut spacing.spaced_before,
                LintFix::Replace { .. } => continue,
            };
            _ = anchors.insert(fix.anchor().id());
        }
        spacing
    }

    fn splits_an_operator(&self, after: usize) -> bool {
        let symbols = |token: &&ErasedSegment| {
            let raw = token.raw();
            !raw.is_empty() && raw.chars().all(|letter| POSTGRES_OPERATOR.contains(letter))
        };
        let (head, tail) = self.tokens.split_at(after);
        let mut left: Vec<_> = head.iter().rev().take_while(symbols).collect();
        left.reverse();
        let left: String = left.iter().map(|token| token.raw().as_str()).collect();
        let right = tail.iter().take_while(symbols);
        let run = right.fold(left.clone(), |run, token| run + token.raw());
        let mut start = 0;
        while start < left.len() {
            let rest = run.get(start..).unwrap_or("");
            let special = rest.contains(|letter| "~!@#%^&|?".contains(letter));
            let operator = if special {
                rest
            } else {
                rest.trim_end_matches(['+', '-'])
            };
            start += operator.len().max(1);
        }
        start > left.len()
    }

    fn changes_a_token(&self, fix: &LintFix) -> bool {
        let Some(place) = self.places.get(&fix.anchor().id()).copied() else {
            return false;
        };
        let gap = |token: &&ErasedSegment| {
            token.is_type(SyntaxKind::Whitespace) || token.is_type(SyntaxKind::Newline)
        };
        let (left, right) = match fix {
            LintFix::CreateBefore { .. } => (place.checked_sub(1), Some(place)),
            LintFix::CreateAfter { .. } => (Some(place), place.checked_add(1)),
            LintFix::Delete { .. } => {
                let (head, tail) = self.tokens.split_at(place);
                let before = head.iter().rev().take_while(gap).count();
                let after = tail.iter().take_while(gap).count();
                let start = place - before;
                let mut spaces = self.tokens.iter().skip(start).take(before + after);
                if spaces.any(|space| !self.deleted.contains(&space.id())) {
                    return false;
                }
                (start.checked_sub(1), Some(place + after))
            }
            LintFix::Replace { .. } => return false,
        };
        let near = |index: Option<usize>| index.and_then(|index| self.tokens.get(index));
        let (Some(left), Some(right)) = (near(left), near(right)) else {
            return false;
        };
        let joins = matches!(fix, LintFix::Delete { .. });
        if self.postgres
            && !joins
            && self
                .splits_an_operator(place + usize::from(matches!(fix, LintFix::CreateAfter { .. })))
        {
            return true;
        }
        if joins
            && (self.spaced_after.contains(&left.id()) || self.spaced_before.contains(&right.id()))
        {
            return false;
        }
        let (Some(last), Some(first)) = (left.raw().chars().last(), right.raw().chars().next())
        else {
            return false;
        };
        changes_a_word(left, last, first, joins)
            || changes_an_account(left.raw(), right.raw(), last)
            || (OPERATOR.contains(last)
                && if joins { OPERATOR } else { "=<>/|&^#" }.contains(first))
    }
}

fn changes_a_word(left: &ErasedSegment, last: char, first: char, joins: bool) -> bool {
    let in_word = |letter: char| letter.is_alphanumeric() || letter == '_';
    let keyword = left.is_type(SyntaxKind::Keyword);
    let prefix = !keyword || left.raw().chars().count() < 3;
    in_word(last)
        && (in_word(first)
            || ("'\"".contains(first) && (joins || prefix))
            || (joins && keyword && first == '.')
            || (joins && left.raw().eq_ignore_ascii_case("delimiter")))
}

fn changes_an_account(left: &str, right: &str, last: char) -> bool {
    left == "@"
        || right == "@"
        || (right.starts_with('@')
            && !right.chars().skip(1).any(|next| OPERATOR.contains(next))
            && (last.is_alphanumeric() || "_\"'`".contains(last)))
}

const POSTGRES_OPERATOR: &str = "~!@#%^&|?+-*/<>=";
const OPERATOR: &str = "~!@#%^&|?+-*/<>=:";

fn is_clickhouse_name(context: &RuleContext<'_>) -> bool {
    context.dialect.name() == DialectKind::Clickhouse
        && (super::guard::is_clickhouse_name(context.segment.raw(), is_called(context))
            || context.parent_stack.last().is_some_and(|parent| {
                parent.is_type(SyntaxKind::EngineFunction) || parent.is_type(SyntaxKind::StructType)
            }))
}

fn is_called(context: &RuleContext<'_>) -> bool {
    context.parent_stack.last().is_some_and(|parent| {
        parent
            .segments()
            .iter()
            .skip_while(|part| part.id() != context.segment.id())
            .skip(1)
            .find(|part| !part.is_meta() && !part.raw().trim().is_empty())
            .is_some_and(|part| part.raw().starts_with('('))
    })
}

fn is_plain_call(call: &ErasedSegment) -> bool {
    [SyntaxKind::FunctionName, SyntaxKind::FunctionContents]
        .iter()
        .all(|kind| call.segments().iter().any(|part| part.is_type(*kind)))
}

fn without_main_query(with: &ErasedSegment) -> ErasedSegment {
    let parts = with
        .segments()
        .iter()
        .map(|part| match part.segments() {
            [bracket, ..] if part.is_type(SyntaxKind::Bracketed) => bracket.clone(),
            _ => part.clone(),
        })
        .collect();
    with.new(parts)
}

fn misplaced_brackets(context: &RuleContext<'_>) -> Vec<LintResult> {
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
