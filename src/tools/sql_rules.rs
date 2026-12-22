use hashbrown::HashMap;
use sqruff_lib::core::config::Value;
use sqruff_lib::core::rules::context::RuleContext;
use sqruff_lib::core::rules::crawlers::Crawler;
use sqruff_lib::core::rules::{Erased as _, ErasedRule, LintResult, Rule, RuleGroups, RuleSet};
use sqruff_lib_core::dialects::syntax::SyntaxKind;
use sqruff_lib_core::lint_fix::LintFix;
use sqruff_lib_core::parser::segments::ErasedSegment;

const LONG_LINES: &str = "LT05";

#[derive(Debug)]
struct LongLines(ErasedRule);

impl Rule for LongLines {
    fn load_from_config(&self, config: &HashMap<String, Value>) -> Result<ErasedRule, String> {
        Ok(Self(self.0.load_from_config(config)?).erased())
    }

    fn config_options(&self) -> Vec<sqruff_lib_core::config::ConfigOption> {
        self.0.config_options()
    }

    fn code(&self) -> &'static str {
        self.0.code()
    }

    fn name(&self) -> &'static str {
        self.0.name()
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
        let mut results = self.0.eval(context);
        for result in &mut results {
            if result
                .fixes
                .iter()
                .any(|fix| moves_comment_of_statement(fix, &context.segment))
            {
                result.fixes.clear();
            }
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

pub(super) fn ruleset() -> RuleSet {
    sqruff_lib::rules::rules()
        .into_iter()
        .map(|rule| {
            if rule.code() == LONG_LINES {
                LongLines(rule).erased()
            } else {
                rule
            }
        })
        .collect()
}
