use biome_diagnostics::{Diagnostic as _, PrintDescription};
use biome_parser::diagnostic::ParseDiagnostic;

use crate::Problem;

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
            text: &str,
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
            let mut found = Vec::new();
            let mut suggestions = crate::analysis::Suggestions::new();
            let mut emit = |signal: &dyn biome_analyze::AnalyzerSignal<$language>| {
                found.extend(read_signal(text, signal, &mut suggestions));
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
            text: &str,
            signal: &dyn biome_analyze::AnalyzerSignal<$language>,
            suggestions: &mut crate::analysis::Suggestions,
        ) -> Option<crate::native::Found> {
            let diagnostic = signal.diagnostic()?;
            let category = biome_diagnostics::Diagnostic::category(&diagnostic)?.name();
            let rule = category.strip_prefix("lint/")?.rsplit('/').next()?;
            let range = diagnostic.get_span().unwrap_or_default();
            let fix = signal
                .actions(biome_analyze::ActionFilter::rule_fix())
                .find(|action| action.applicability == biome_diagnostics::Applicability::Always)
                .and_then(|action| {
                    let part = action.mutation.root().clone();
                    let start: usize = part.text_range_with_trivia().start().into();
                    let text = text.get(start..)?;
                    let after = action.mutation.commit();
                    let mut change = crate::change_between(text, &part.detach(), &after, false)?;
                    change.start += start;
                    change.end += start;
                    Some(change)
                })
                .filter(|change| suggestions.has_room_for(&change.text));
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
