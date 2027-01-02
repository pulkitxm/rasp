use std::cell::RefCell;
use std::ops::ControlFlow;
use std::sync::{Arc, LazyLock};

use biome_analyze::{
    ActionFilter, AnalysisFilter, Analyzer, AnalyzerConfiguration, AnalyzerContext,
    AnalyzerOptions, AnalyzerRules, AnalyzerSignal, ApplySuppression, InspectMatcher,
    MetadataRegistry, Never, RegistryVisitor, RuleAction, RuleFilter, RuleKey, RuleRegistry,
    SuppressionAction, options::RuleOptions,
};
use biome_aria::AriaRoles;
use biome_diagnostics::{Category, Diagnostic, PrintDescription};
use biome_js_parser::JsParserOptions;
use biome_js_syntax::{AnyJsRoot, JsLanguage, JsSyntaxKind, JsSyntaxToken};
use biome_languages::javascript::LanguageVariant;
use biome_rowan::{AstNode, BatchMutation, TextRange};
use camino::Utf8Path;
use rustc_hash::FxHashMap;
use serde_json::Value;

use crate::services::embedded::EmbeddedService;
use crate::services::project::Project;
use crate::{assist, lint, rules, suppression};

pub use biome_languages::JsFileSource;
pub use biome_rule_options::organize_imports::OrganizeImportsOptions;

pub(crate) type JsRuleAction = RuleAction<JsLanguage>;

const ROUNDS: usize = 10;

static METADATA: LazyLock<MetadataRegistry> = LazyLock::new(|| {
    let mut metadata = MetadataRegistry::default();
    metadata.record_category::<assist::Assist>();
    metadata.record_category::<lint::Lint>();
    metadata
});

type Parsed = (Box<str>, JsFileSource, Result<AnyJsRoot, NotParsed>);

thread_local! {
    static LAST: RefCell<Option<Parsed>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub start: usize,
    pub end: usize,
    pub message: String,
    pub fix: Option<Change>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub start: usize,
    pub end: usize,
    pub text: String,
    pub is_safe: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotParsed;

struct NoSuppression;

impl SuppressionAction for NoSuppression {
    type Language = JsLanguage;

    fn find_token_for_inline_suppression(
        &self,
        _: JsSyntaxToken,
    ) -> Option<ApplySuppression<JsLanguage>> {
        None
    }

    fn apply_inline_suppression(
        &self,
        _: &mut BatchMutation<JsLanguage>,
        _: ApplySuppression<JsLanguage>,
        _: &str,
        _: &str,
        _: &TextRange,
    ) {
    }

    fn suppression_top_level_comment(&self, _: &str) -> String {
        String::new()
    }
}

pub fn source_of(path: &Utf8Path) -> Option<JsFileSource> {
    let source = JsFileSource::try_from(path).ok()?;
    if source.variant() == LanguageVariant::Standard && !source.is_typescript() {
        return Some(source.with_variant(LanguageVariant::Jsx));
    }
    Some(source)
}

pub fn source_in_page(is_module: bool) -> JsFileSource {
    if is_module {
        JsFileSource::js_module()
    } else {
        JsFileSource::js_script()
    }
}

fn parsed(text: &str, source: JsFileSource) -> Result<AnyJsRoot, NotParsed> {
    LAST.with_borrow_mut(|last| {
        if let Some((known, kind, root)) = last
            && **known == *text
            && *kind == source
        {
            return root.clone();
        }
        let parsed = biome_js_parser::parse(text, source, JsParserOptions::default());
        let root = if parsed.has_errors() {
            Err(NotParsed)
        } else {
            Ok(parsed.tree())
        };
        *last = Some((text.into(), source, root.clone()));
        root
    })
}

fn analyzed(
    root: &AnyJsRoot,
    source: JsFileSource,
    path: &Utf8Path,
    wanted: Vec<(RuleKey, RuleOptions)>,
    mut tell: impl FnMut(&dyn AnalyzerSignal<JsLanguage>),
) {
    let enabled: Vec<RuleFilter<'_>> = wanted.iter().map(|(rule, _)| (*rule).into()).collect();
    let is_wanted = |name| wanted.iter().any(|(rule, _)| rule.rule_name() == name);
    let project = Project::of(path);
    let manifest = is_wanted("noUndeclaredDependencies").then(|| project.manifest());
    let turborepo = is_wanted("noUndeclaredEnvVars").then(|| project.turborepo());
    let mut rules = AnalyzerRules::default();
    for (rule, options) in wanted {
        rules.push_rule(rule, options);
    }
    let options = AnalyzerOptions::default()
        .with_file_path(path)
        .with_configuration(AnalyzerConfiguration::default().with_rules(rules));
    let filter = AnalysisFilter::from_enabled_rules(&enabled);
    let mut registry = RuleRegistry::builder(&filter, root);
    registry.record_category::<assist::Assist>();
    registry.record_category::<lint::Lint>();
    let (registry, mut services, _, visitors) = registry.build();
    services.insert_service(source);
    services.insert_service(Arc::new(AriaRoles));
    services.insert_service(EmbeddedService);
    services.insert_service(project);
    if let Some(manifest) = manifest {
        services.insert_service(manifest);
    }
    if let Some(turborepo) = turborepo {
        services.insert_service(turborepo);
    }
    let mut emit = |signal: &dyn AnalyzerSignal<JsLanguage>| {
        tell(signal);
        ControlFlow::<Never>::Continue(())
    };
    let mut analyzer = Analyzer::new(
        &METADATA,
        InspectMatcher::new(registry, |_| {}),
        Box::new(suppression::CommentSuppression),
        Box::new(NoSuppression),
        &mut emit,
    );
    for ((phase, _), visitor) in visitors {
        analyzer.add_visitor(phase, visitor);
    }
    _ = analyzer.run(AnalyzerContext {
        root: root.clone(),
        range: None,
        services,
        options: &options,
    });
}

fn organizer(options: &OrganizeImportsOptions) -> (RuleKey, RuleOptions) {
    (
        RuleKey::new("source", "organizeImports"),
        RuleOptions::new(options.clone(), None),
    )
}

pub fn unorganized(
    text: &str,
    source: JsFileSource,
    path: &Utf8Path,
    options: &OrganizeImportsOptions,
) -> Result<Vec<Problem>, NotParsed> {
    let root = parsed(text, source)?;
    let mut found = Vec::new();
    analyzed(&root, source, path, vec![organizer(options)], |signal| {
        if signal.actions(ActionFilter::rule_fix()).next().is_none() {
            return;
        }
        found.extend(problem(signal, None));
    });
    Ok(found)
}

pub fn organized(
    text: &str,
    source: JsFileSource,
    path: &Utf8Path,
    options: &OrganizeImportsOptions,
) -> Result<Option<Change>, NotParsed> {
    let mut root = parsed(text, source)?;
    for _ in 0..ROUNDS {
        let mut next = None;
        analyzed(&root, source, path, vec![organizer(options)], |signal| {
            if next.is_none() {
                next = signal
                    .actions(ActionFilter::rule_fix())
                    .next()
                    .map(|action| action.mutation.commit());
            }
        });
        let Some(changed) = next.and_then(AnyJsRoot::cast) else {
            break;
        };
        root = changed;
    }
    Ok(changed(text, &root.syntax().to_string(), true))
}

const MOST_TEXT_FOR_SUGGESTIONS: usize = 64 << 20;

pub(crate) struct Suggestions {
    text_left: usize,
}

impl Suggestions {
    pub(crate) const fn new() -> Self {
        Self {
            text_left: MOST_TEXT_FOR_SUGGESTIONS,
        }
    }

    pub(crate) const fn has_room_for(&mut self, text: &str) -> bool {
        let Some(left) = self.text_left.checked_sub(text.len()) else {
            return false;
        };
        self.text_left = left;
        true
    }
}

const KEEPS_BEHAVIOUR: [&str; 3] = ["noOctalEscape", "noUnusedTemplateLiteral", "useWhile"];

fn is_a_statement_of_its_own(root: &AnyJsRoot, signal: &dyn AnalyzerSignal<JsLanguage>) -> bool {
    let range = signal
        .diagnostic()
        .and_then(|diagnostic| diagnostic.get_span());
    range.is_some_and(|range| {
        root.syntax()
            .covering_element(range)
            .ancestors()
            .take_while(|node| node.text_trimmed_range() == range)
            .filter_map(|node| node.parent())
            .any(|parent| parent.kind() == JsSyntaxKind::JS_EXPRESSION_STATEMENT)
    })
}

pub fn organizer_options(options: &Value) -> Result<OrganizeImportsOptions, String> {
    rules::read(options)
}

pub fn check_options(rule: &str, options: &Value) -> Result<(), String> {
    rules::options(rule, options).map(drop)
}

pub fn problems(
    text: &str,
    source: JsFileSource,
    path: &Utf8Path,
    asked: &[(&'static str, Value)],
) -> Result<FxHashMap<&'static str, Vec<Problem>>, NotParsed> {
    let root = parsed(text, source)?;
    let wanted: Vec<_> = asked
        .iter()
        .filter_map(|(name, options)| {
            Some((rules::key(name)?, rules::options(name, options).ok()?))
        })
        .collect();
    let mut found: FxHashMap<&'static str, Vec<Problem>> = FxHashMap::default();
    let mut suggestions = Suggestions::new();
    analyzed(&root, source, path, wanted, |signal| {
        let Some(diagnostic) = signal.diagnostic() else {
            return;
        };
        let category = diagnostic.category().map_or("", Category::name);
        let Some((rule, _)) = asked.iter().find(|(name, _)| {
            category
                .strip_prefix("lint/")
                .and_then(|category| category.split_once('/'))
                .is_some_and(|(_, rule)| rule == *name)
        }) else {
            return;
        };
        let fix = signal
            .actions(ActionFilter::rule_fix())
            .next()
            .filter(|_| KEEPS_BEHAVIOUR.contains(rule) || suggestions.has_room_for(text))
            .and_then(|action| {
                let is_safe =
                    KEEPS_BEHAVIOUR.contains(rule) && !is_a_statement_of_its_own(&root, signal);
                let after = action.mutation.commit();
                changed(text, &after.to_string(), is_safe)
            });
        found.entry(rule).or_default().extend(problem(signal, fix));
    });
    Ok(found)
}

fn problem(signal: &dyn AnalyzerSignal<JsLanguage>, fix: Option<Change>) -> Option<Problem> {
    let diagnostic = signal.diagnostic()?;
    let range = diagnostic.get_span().unwrap_or_default();
    Some(Problem {
        start: range.start().into(),
        end: range.end().into(),
        message: PrintDescription(&diagnostic).to_string(),
        fix,
    })
}

pub(crate) fn changed(before: &str, after: &str, is_safe: bool) -> Option<Change> {
    let same = |(a, b): &(char, char)| a == b;
    let start: usize = before
        .chars()
        .zip(after.chars())
        .take_while(same)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let (old, new) = (before.get(start..)?, after.get(start..)?);
    let end: usize = old
        .chars()
        .rev()
        .zip(new.chars().rev())
        .take_while(same)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let old = old.get(..old.len() - end)?;
    let new = new.get(..new.len() - end)?;
    (!old.is_empty() || !new.is_empty()).then(|| Change {
        start,
        end: start + old.len(),
        text: new.to_owned(),
        is_safe,
    })
}
