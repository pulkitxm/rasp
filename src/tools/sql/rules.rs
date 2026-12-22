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
        if self.code() == "LT05" {
            for result in &mut results {
                if result
                    .fixes
                    .iter()
                    .any(|fix| moves_comment_of_statement(fix, &context.segment))
                {
                    result.fixes.clear();
                }
            }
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
            let tokens: Vec<_> = context
                .segment
                .get_raw_segments()
                .into_iter()
                .filter(|token| !token.is_meta())
                .collect();
            let places: HashMap<_, _> = tokens
                .iter()
                .enumerate()
                .map(|(place, token)| (token.id(), place))
                .collect();
            results.retain(|result| {
                !result.fixes.iter().any(|fix| {
                    places
                        .get(&fix.anchor().id())
                        .is_some_and(|place| changes_a_token(&tokens, *place, fix))
                })
            });
        }
        results
    }
}

fn moves_comment_of_statement(fix: &LintFix, root: &ErasedSegment) -> bool {
    let LintFix::Delete { anchor } = fix else {
        return false;
    };
    anchor.is_type(SyntaxKind::InlineComment)
        && root
            .get_raw_segments()
            .iter()
            .rev()
            .skip_while(|segment| *segment != anchor)
            .skip(1)
            .find(|segment| !segment.raw().trim().is_empty())
            .is_some_and(|segment| segment.raw() == ";")
}

fn verbatim_parts(context: &RuleContext<'_>) -> HashSet<u32> {
    let kind = match context.dialect.name() {
        DialectKind::Databricks | DialectKind::Sparksql => SyntaxKind::SetStatement,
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

fn changes_a_token(tokens: &[ErasedSegment], place: usize, fix: &LintFix) -> bool {
    let (before, after, joins) = match fix {
        LintFix::CreateBefore { .. } => (1, 0, false),
        LintFix::CreateAfter { .. } => (0, 1, false),
        LintFix::Delete { .. } => (1, 1, true),
        LintFix::Replace { .. } => return false,
    };
    let near = |index: Option<usize>| index.and_then(|index| tokens.get(index));
    let (Some(left), Some(right)) = (
        near(place.checked_sub(before)),
        near(place.checked_add(after)),
    ) else {
        return false;
    };
    let (Some(last), Some(first)) = (left.raw().chars().last(), right.raw().chars().next()) else {
        return false;
    };
    changes_a_word(left, last, first, joins)
        || changes_an_account(left.raw(), right.raw(), last)
        || (OPERATOR.contains(last) && if joins { OPERATOR } else { "=<>/|&^#" }.contains(first))
}

fn changes_a_word(left: &ErasedSegment, last: char, first: char, joins: bool) -> bool {
    let in_word = |letter: char| letter.is_alphanumeric() || letter == '_';
    let keyword = left.is_type(SyntaxKind::Keyword);
    let prefix = !keyword || left.raw().chars().count() < 3;
    in_word(last)
        && (in_word(first)
            || ("'\"".contains(first) && (joins || prefix))
            || (joins && keyword && (first == '.' || OPERATOR.contains(first))))
}

fn changes_an_account(left: &str, right: &str, last: char) -> bool {
    left == "@"
        || right == "@"
        || (right.starts_with('@')
            && !right.chars().skip(1).any(|next| OPERATOR.contains(next))
            && (last.is_alphanumeric() || "_\"'`".contains(last)))
}

const OPERATOR: &str = "~!@#%^&|?+-*/<>=:";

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
