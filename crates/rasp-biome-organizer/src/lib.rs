pub mod assist;
mod suppression;

use std::ops::ControlFlow;
use std::sync::LazyLock;

use biome_analyze::{
    ActionFilter, AnalysisFilter, Analyzer, AnalyzerConfiguration, AnalyzerContext,
    AnalyzerOptions, AnalyzerRules, AnalyzerSignal, ApplySuppression, InspectMatcher,
    MetadataRegistry, Never, RegistryVisitor, RuleAction, RuleKey, RuleRegistry, SuppressionAction,
    options::RuleOptions,
};
use biome_diagnostics::PrintDescription;
use biome_js_parser::JsParserOptions;
use biome_js_syntax::{AnyJsRoot, JsLanguage, JsSyntaxToken};
use biome_languages::javascript::LanguageVariant;
use biome_rowan::{AstNode, BatchMutation, TextRange};
use camino::Utf8Path;

pub use biome_languages::JsFileSource;
pub use biome_rule_options::organize_imports::OrganizeImportsOptions;

pub(crate) type JsRuleAction = RuleAction<JsLanguage>;

const ROUNDS: usize = 10;

static METADATA: LazyLock<MetadataRegistry> = LazyLock::new(|| {
    let mut metadata = MetadataRegistry::default();
    metadata.record_category::<assist::Assist>();
    metadata
});

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unorganized {
    pub start: usize,
    pub end: usize,
    pub message: String,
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

fn parsed(text: &str, source: JsFileSource) -> Result<AnyJsRoot, NotParsed> {
    let parsed = biome_js_parser::parse(text, source, JsParserOptions::default());
    if parsed.has_errors() {
        return Err(NotParsed);
    }
    Ok(parsed.tree())
}

fn analyzed(
    root: &AnyJsRoot,
    source: JsFileSource,
    path: &Utf8Path,
    options: &OrganizeImportsOptions,
    mut tell: impl FnMut(&dyn AnalyzerSignal<JsLanguage>),
) {
    let mut rules = AnalyzerRules::default();
    rules.push_rule(
        RuleKey::new("source", "organizeImports"),
        RuleOptions::new(options.clone(), None),
    );
    let options = AnalyzerOptions::default()
        .with_file_path(path)
        .with_configuration(AnalyzerConfiguration::default().with_rules(rules));
    let filter = AnalysisFilter::default();
    let mut registry = RuleRegistry::builder(&filter, root);
    registry.record_category::<assist::Assist>();
    let (registry, mut services, _, visitors) = registry.build();
    services.insert_service(source);
    let mut emit = |signal: &dyn AnalyzerSignal<JsLanguage>| {
        tell(signal);
        ControlFlow::<Never>::Continue(())
    };
    let mut analyzer = Analyzer::new(
        &METADATA,
        InspectMatcher::new(registry, |_| {}),
        Box::new(suppression::JsSuppression),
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

pub fn unorganized(
    text: &str,
    source: JsFileSource,
    path: &Utf8Path,
    options: &OrganizeImportsOptions,
) -> Result<Vec<Unorganized>, NotParsed> {
    let root = parsed(text, source)?;
    let mut found = Vec::new();
    analyzed(&root, source, path, options, |signal| {
        if signal.actions(ActionFilter::rule_fix()).next().is_none() {
            return;
        }
        if let Some(diagnostic) = signal.diagnostic()
            && let Some(range) = diagnostic.get_span()
        {
            found.push(Unorganized {
                start: range.start().into(),
                end: range.end().into(),
                message: PrintDescription(&diagnostic).to_string(),
            });
        }
    });
    Ok(found)
}

pub fn organized(
    text: &str,
    source: JsFileSource,
    path: &Utf8Path,
    options: &OrganizeImportsOptions,
) -> Result<String, NotParsed> {
    let mut root = parsed(text, source)?;
    for _ in 0..ROUNDS {
        let mut next = None;
        analyzed(&root, source, path, options, |signal| {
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
    Ok(root.syntax().to_string())
}
