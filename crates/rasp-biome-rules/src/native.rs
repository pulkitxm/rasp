use biome_diagnostics::{Diagnostic as _, PrintDescription};
use biome_parser::diagnostic::ParseDiagnostic;
use biome_rowan::{Language, SyntaxElement, SyntaxNode, TextRange};

use crate::{Change, Problem};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub rule: &'static str,
    pub problem: Problem,
}

pub(crate) fn unread(error: Option<&ParseDiagnostic>) -> Problem {
    let range = error
        .and_then(|error| error.location().span)
        .unwrap_or_default();
    Problem {
        start: range.start().into(),
        end: range.end().into(),
        message: error
            .map(|error| PrintDescription(error).to_string())
            .unwrap_or_default(),
        fix: None,
    }
}

pub(crate) fn change<L: Language>(
    before: &SyntaxNode<L>,
    after: &SyntaxNode<L>,
    near: TextRange,
) -> Option<Change> {
    let (old, new) =
        smallest_changed(before, after, near).unwrap_or_else(|| (before.clone(), after.clone()));
    let start: usize = old.text_range_with_trivia().start().into();
    let mut change = crate::changed(&old.to_string(), &new.to_string(), false)?;
    change.start += start;
    change.end += start;
    Some(change)
}

fn smallest_changed<L: Language>(
    before: &SyntaxNode<L>,
    after: &SyntaxNode<L>,
    near: TextRange,
) -> Option<(SyntaxNode<L>, SyntaxNode<L>)> {
    let removed = length(before).checked_sub(length(after))?;
    if removed == 0 {
        return None;
    }
    let mut way: Vec<SyntaxNode<L>> = match before.covering_element(near) {
        SyntaxElement::Node(node) => node.ancestors().collect(),
        SyntaxElement::Token(token) => token.ancestors().collect(),
    };
    let mut smallest = (way.pop()?, after.clone());
    while let Some(old) = way.pop() {
        if old.index() >= smallest.1.slots().len() {
            break;
        }
        let slot = u32::try_from(old.index()).ok()?;
        let Some(SyntaxElement::Node(new)) = smallest.1.element_in_slot(slot) else {
            break;
        };
        if length(&old) != length(&new) + removed {
            break;
        }
        smallest = (old, new);
    }
    Some(smallest)
}

fn length<L: Language>(node: &SyntaxNode<L>) -> u32 {
    node.text_range_with_trivia().len().into()
}

macro_rules! rules_for {
    ($language:ty, $token:ty, $($group:ident::$file:ident::$rule:ident,)*) => {
        static METADATA: std::sync::LazyLock<biome_analyze::MetadataRegistry> =
            std::sync::LazyLock::new(|| {
                let mut metadata = biome_analyze::MetadataRegistry::default();
                biome_analyze::RegistryVisitor::record_category::<lint::Lint>(&mut metadata);
                metadata
            });

        struct NoSuppression;

        impl biome_analyze::SuppressionAction for NoSuppression {
            type Language = $language;

            fn find_token_for_inline_suppression(
                &self,
                _: $token,
            ) -> Option<biome_analyze::ApplySuppression<$language>> {
                None
            }

            fn apply_inline_suppression(
                &self,
                _: &mut biome_rowan::BatchMutation<$language>,
                _: biome_analyze::ApplySuppression<$language>,
                _: &str,
                _: &str,
                _: &biome_rowan::TextRange,
            ) {
            }

            fn suppression_top_level_comment(&self, _: &str) -> String {
                String::new()
            }
        }

        pub const NAMES: &[&str] = &[
            $(<lint::$group::$file::$rule as biome_analyze::RuleMeta>::METADATA.name,)*
        ];

        fn setting(
            name: &str,
            options: &serde_json::Value,
        ) -> Result<Option<(biome_analyze::RuleKey, biome_analyze::options::RuleOptions)>, String> {
            $(if name == <lint::$group::$file::$rule as biome_analyze::RuleMeta>::METADATA.name {
                type Options = <lint::$group::$file::$rule as biome_analyze::Rule>::Options;
                let options = crate::rules::read::<Options>(options)?;
                return Ok(Some((
                    biome_analyze::RuleKey::rule::<lint::$group::$file::$rule>(),
                    biome_analyze::options::RuleOptions::new(options, None),
                )));
            })*
            Ok(None)
        }

        pub struct Rules {
            keys: Vec<biome_analyze::RuleKey>,
            options: biome_analyze::AnalyzerOptions,
        }

        pub fn rules<'a>(
            path: &camino::Utf8Path,
            wanted: impl IntoIterator<Item = (&'a str, &'a serde_json::Value)>,
        ) -> Result<Rules, String> {
            let mut keys = Vec::new();
            let mut rules = biome_analyze::AnalyzerRules::default();
            for (name, options) in wanted {
                let setting = setting(name, options)?;
                let (key, options) = setting.ok_or_else(|| format!("there is no rule {name}"))?;
                rules.push_rule(key, options);
                keys.push(key);
            }
            let configuration = biome_analyze::AnalyzerConfiguration::default().with_rules(rules);
            Ok(Rules {
                keys,
                options: biome_analyze::AnalyzerOptions::default()
                    .with_file_path(path)
                    .with_configuration(configuration),
            })
        }

        fn run(
            root: biome_analyze::LanguageRoot<$language>,
            rules: &Rules,
            add_services: impl FnOnce(&mut biome_analyze::ServiceBag),
        ) -> Vec<crate::native::Found> {
            let enabled: Vec<biome_analyze::RuleFilter<'_>> =
                rules.keys.iter().map(|key| (*key).into()).collect();
            let filter = biome_analyze::AnalysisFilter::from_enabled_rules(&enabled);
            let mut registry = biome_analyze::RuleRegistry::builder(&filter, &root);
            biome_analyze::RegistryVisitor::record_category::<lint::Lint>(&mut registry);
            let (registry, mut services, _, visitors) = registry.build();
            add_services(&mut services);
            let before = biome_rowan::AstNode::syntax(&root).clone();
            let mut found = Vec::new();
            let mut emit = |signal: &dyn biome_analyze::AnalyzerSignal<$language>| {
                found.extend(read_signal(&before, signal));
                std::ops::ControlFlow::<biome_analyze::Never>::Continue(())
            };
            let mut analyzer = biome_analyze::Analyzer::new(
                &METADATA,
                biome_analyze::InspectMatcher::new(registry, |_| {}),
                Box::new(crate::suppression::CommentSuppression),
                Box::new(NoSuppression),
                &mut emit,
            );
            for ((phase, _), visitor) in visitors {
                analyzer.add_visitor(phase, visitor);
            }
            _ = analyzer.run(biome_analyze::AnalyzerContext {
                root,
                range: None,
                services,
                options: &rules.options,
            });
            found
        }

        fn read_signal(
            before: &biome_rowan::SyntaxNode<$language>,
            signal: &dyn biome_analyze::AnalyzerSignal<$language>,
        ) -> Option<crate::native::Found> {
            let diagnostic = signal.diagnostic()?;
            let category = biome_diagnostics::Diagnostic::category(&diagnostic)?.name();
            let rule = category.strip_prefix("lint/")?.rsplit('/').next()?;
            let range = diagnostic.get_span().unwrap_or_default();
            let fix = signal
                .actions(biome_analyze::ActionFilter::rule_fix())
                .next()
                .filter(|action| {
                    action.applicability == biome_diagnostics::Applicability::Always
                })
                .and_then(|action| {
                    crate::native::change(before, &action.mutation.commit(), range)
                });
            Some(crate::native::Found {
                rule: NAMES.iter().copied().find(|name| *name == rule)?,
                problem: crate::Problem {
                    start: range.start().into(),
                    end: range.end().into(),
                    message: biome_diagnostics::PrintDescription(&diagnostic)
                        .to_string()
                        .trim_end()
                        .to_owned(),
                    fix,
                },
            })
        }
    };
}

pub(crate) use rules_for;
