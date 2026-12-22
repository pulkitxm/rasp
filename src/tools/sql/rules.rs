use std::sync::LazyLock;

use hashbrown::HashMap;
use sqruff_lib::core::config::Value;
use sqruff_lib::core::rules::context::RuleContext;
use sqruff_lib::core::rules::crawlers::Crawler;
use sqruff_lib::core::rules::{Erased as _, ErasedRule, LintResult, Rule, RuleGroups, RuleSet};
use sqruff_lib::rules::layout::lt08::RuleLT08;
use sqruff_lib_core::dialects::syntax::SyntaxKind;

pub(super) static RULES: LazyLock<RuleSet> = LazyLock::new(|| {
    sqruff_lib::rules::rules()
        .into_iter()
        .map(|rule| match rule.code() {
            "LT08" => BlankLineAfterTable.erased(),
            _ => rule,
        })
        .collect()
});

macro_rules! described_by {
    ($rule:expr) => {
        fn load_from_config(&self, _: &HashMap<String, Value>) -> Result<ErasedRule, String> {
            Ok(Self.erased())
        }

        fn name(&self) -> &'static str {
            $rule.name()
        }

        fn code(&self) -> &'static str {
            $rule.code()
        }

        fn description(&self) -> &'static str {
            $rule.description()
        }

        fn long_description(&self) -> &'static str {
            $rule.long_description()
        }

        fn groups(&self) -> &'static [RuleGroups] {
            $rule.groups()
        }

        fn is_fix_compatible(&self) -> bool {
            $rule.is_fix_compatible()
        }

        fn crawl_behaviour(&self) -> Crawler {
            $rule.crawl_behaviour()
        }
    };
}

#[derive(Debug)]
struct BlankLineAfterTable;

impl Rule for BlankLineAfterTable {
    described_by!(RuleLT08);

    fn eval(&self, context: &RuleContext<'_>) -> Vec<LintResult> {
        let parts = context
            .segment
            .segments()
            .iter()
            .map(|part| match part.segments() {
                [bracket, ..] if part.is_type(SyntaxKind::Bracketed) => bracket.clone(),
                _ => part.clone(),
            })
            .collect();
        RuleLT08.eval(&RuleContext::new(
            context.tables,
            context.dialect,
            context.config,
            context.segment.new(parts),
        ))
    }
}
