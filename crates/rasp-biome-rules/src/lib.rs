pub mod a11y;
pub mod assist;
pub mod ast_utils;
pub mod css;
pub mod frameworks;
pub mod html;
pub mod json;
pub mod lint;
pub mod native;
pub mod react;
mod rules;
pub mod services;
pub mod shared;
mod suppression;
pub mod utils;

use std::cell::RefCell;
use std::ops::ControlFlow;
use std::sync::{Arc, LazyLock};

use biome_analyze::{
    ActionFilter, AnalysisFilter, Analyzer, AnalyzerConfiguration, AnalyzerContext,
    AnalyzerOptions, AnalyzerRules, AnalyzerSignal, ApplySuppression, InspectMatcher,
    MetadataRegistry, Never, RegistryVisitor, RuleAction, RuleKey, RuleRegistry, SuppressionAction,
    options::RuleOptions,
};
use biome_aria::AriaRoles;
use biome_console::MarkupBuf;
use biome_diagnostics::{Diagnostic, PrintDescription};
use biome_js_parser::{JsParserOptions, Parse};
use biome_js_syntax::{AnyJsRoot, JsLanguage, JsSyntaxKind, JsSyntaxToken};
use biome_languages::javascript::{LanguageVariant, ModuleKind};
use biome_rowan::{AstNode, BatchMutation, Direction, TextRange};
use camino::Utf8Path;
use serde_json::Value;

use crate::services::embedded::EmbeddedService;
use crate::services::project::Project;
use crate::utils::commonjs::is_commonjs;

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

type Parsed = (Box<str>, JsFileSource, (AnyJsRoot, bool));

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
    pub message: String,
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

fn read(text: &str, source: JsFileSource) -> Parse<AnyJsRoot> {
    let options = JsParserOptions::default().with_parse_class_parameter_decorators();
    biome_js_parser::parse(text, source, options)
}

fn parsed(text: &str, source: JsFileSource) -> Result<AnyJsRoot, NotParsed> {
    let (root, has_errors) = parsed_with_errors(text, source);
    if has_errors { Err(NotParsed) } else { Ok(root) }
}

fn parsed_with_errors(text: &str, source: JsFileSource) -> (AnyJsRoot, bool) {
    LAST.with_borrow_mut(|last| {
        if let Some((known, kind, root)) = last
            && **known == *text
            && *kind == source
        {
            return root.clone();
        }
        let parsed = read(text, source);
        let root = (parsed.tree(), parsed.has_errors());
        *last = Some((text.into(), source, root.clone()));
        root
    })
}

fn analyzed(
    root: &AnyJsRoot,
    source: JsFileSource,
    path: &Utf8Path,
    rule: RuleKey,
    options: RuleOptions,
    mut tell: impl FnMut(&dyn AnalyzerSignal<JsLanguage>),
) {
    let rule_name = rule.rule_name();
    let enabled = [rule.into()];
    let mut rules = AnalyzerRules::default();
    rules.push_rule(rule, options);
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
    let project = Project::of(path);
    match rule_name {
        "noUndeclaredDependencies" => services.insert_service(project.manifest()),
        "noUndeclaredEnvVars" => services.insert_service(project.turborepo()),
        _ => services.insert_service(project),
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
    let (rule, options) = organizer(options);
    let mut found = Vec::new();
    analyzed(&root, source, path, rule, options, |signal| {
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
        let (rule, options) = organizer(options);
        let mut next = None;
        analyzed(&root, source, path, rule, options, |signal| {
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
    Ok(changed(
        text,
        &root.syntax().to_string(),
        "Sort the imports and exports".to_owned(),
        true,
    ))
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
    rule: &str,
    options: &Value,
    writes_fixes: bool,
) -> Vec<Problem> {
    let (Some(rule), Ok(options)) = (rules::key(rule), rules::options(rule, options)) else {
        return Vec::new();
    };
    let (mut root, _) = parsed_with_errors(text, source);
    let mut source = source;
    if ASK_FOR_A_MODULE.contains(&rule.rule_name()) && is_commonjs(&root, path) {
        source = source.with_module_kind(ModuleKind::Script);
        root = read(text, source).tree();
    }
    let category = format!("lint/{}/{}", rule.group(), rule.rule_name());
    let mut found = Vec::new();
    analyzed(&root, source, path, rule, options, |signal| {
        let is_of_rule = signal.diagnostic().is_some_and(|diagnostic| {
            diagnostic
                .category()
                .is_some_and(|name| name.name() == category)
        });
        if !is_of_rule {
            return;
        }
        let fix = signal
            .actions(ActionFilter::rule_fix())
            .next()
            .and_then(|action| {
                let is_safe = KEEPS_BEHAVIOUR.contains(&rule.rule_name())
                    && !is_a_statement_of_its_own(&root, signal);
                let message = said(&action.message);
                let after = action.mutation.commit().to_string();
                changed(text, &after, message, is_safe)
            });
        found.extend(problem(signal, fix));
    });
    if writes_fixes {
        withhold_what_breaks(&root, text, source, rule, &mut found);
    }
    found
}

const ASK_FOR_A_MODULE: [&str; 3] = [
    "noGlobalDirnameFilename",
    "noRedundantUseStrict",
    "useStrictMode",
];

const WRITES_COMMENTS: &str = "useSingleJsDocAsterisk";

fn comments(root: &AnyJsRoot) -> Vec<String> {
    let tokens = root.syntax().descendants_tokens(Direction::Next);
    let mut found: Vec<String> = tokens
        .flat_map(|token| {
            let before = token.leading_trivia().pieces();
            let after = token.trailing_trivia().pieces();
            before.chain(after).collect::<Vec<_>>()
        })
        .filter(|piece| piece.is_comments())
        .map(|piece| piece.text().trim_end().to_owned())
        .collect();
    found.sort_unstable();
    found
}

/// Takes back every fix after which the file is not read any more or has other comments.
/// Fixes of different places are tried together, so that most files are read once.
fn withhold_what_breaks(
    root: &AnyJsRoot,
    text: &str,
    source: JsFileSource,
    rule: RuleKey,
    found: &mut [Problem],
) {
    let mut left: Vec<usize> = (0..found.len())
        .filter(|&index| found[index].fix.is_some())
        .collect();
    if left.is_empty() {
        return;
    }
    left.sort_by_key(|&index| found[index].fix.as_ref().map(|fix| (fix.start, fix.end)));
    let known = comments(root);
    let is_kept = |fixes: &[&Change]| {
        let parsed = read(&with_fixes(text, fixes), source);
        if parsed.has_errors() {
            return false;
        }
        let after = comments(&parsed.tree());
        known == after || (rule.rule_name() == WRITES_COMMENTS && known.len() == after.len())
    };
    let mut broken = Vec::new();
    while !left.is_empty() {
        let mut end = None;
        let (group, later): (Vec<usize>, Vec<usize>) = left.iter().partition(|&&index| {
            let Some(fix) = &found[index].fix else {
                return true;
            };
            let is_apart = end.is_none_or(|end| fix.start > end);
            if is_apart {
                end = Some(fix.end);
            }
            is_apart
        });
        let mut groups = vec![group];
        while let Some(group) = groups.pop() {
            let fixes: Vec<&Change> = group
                .iter()
                .filter_map(|&index| found[index].fix.as_ref())
                .collect();
            if is_kept(&fixes) {
                continue;
            }
            if group.len() < 2 {
                broken.extend(group);
            } else {
                let (first, second) = group.split_at(group.len() / 2);
                groups.extend([first.to_vec(), second.to_vec()]);
            }
        }
        left = later;
    }
    for index in broken {
        found[index].fix = None;
    }
}

fn with_fixes(text: &str, fixes: &[&Change]) -> String {
    let mut after = String::with_capacity(text.len());
    let mut end = 0;
    for fix in fixes {
        after.push_str(text.get(end..fix.start).unwrap_or_default());
        after.push_str(&fix.text);
        end = fix.end;
    }
    after.push_str(text.get(end..).unwrap_or_default());
    after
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

fn said(message: &MarkupBuf) -> String {
    let parts = message.0.iter().map(|part| part.content.as_str());
    parts.collect::<String>().trim_end_matches('.').to_owned()
}

fn changed(before: &str, after: &str, message: String, is_safe: bool) -> Option<Change> {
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
        message,
        start,
        end: start + old.len(),
        text: new.to_owned(),
        is_safe,
    })
}
