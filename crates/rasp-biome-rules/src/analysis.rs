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
use biome_js_parser::{JsParserOptions, Parse};
use biome_js_syntax::{
    AnyJsModuleItem, AnyJsRoot, JsLanguage, JsSyntaxKind, JsSyntaxNode, JsSyntaxToken,
};
use biome_languages::javascript::{JsEmbeddingKind, LanguageVariant, ModuleKind};
use biome_package::PackageType;
use biome_rowan::{
    AstNode, BatchMutation, Direction, Language, SyntaxElement, SyntaxNode, SyntaxTriviaPiece,
    TextRange, TextSize,
};
use camino::Utf8Path;
use rustc_hash::FxHashMap;
use serde_json::Value;

use crate::repairs::Repair;
use crate::services::embedded::EmbeddedService;
use crate::services::project::Project;
use crate::{assist, lint, repairs, rules, suppression};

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotParsed {
    pub start: usize,
    pub reason: String,
}

impl NotParsed {
    fn from(parsed: &Parse<AnyJsRoot>) -> Option<Self> {
        let first = parsed.diagnostics().first()?;
        Some(Self {
            start: first.span().unwrap_or_default().start().into(),
            reason: PrintDescription(first).to_string(),
        })
    }
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Vue { setup: bool },
    Svelte,
    Frontmatter,
    Script,
}

pub fn source_in_component(part: Part, is_typescript: bool, is_jsx: bool) -> JsFileSource {
    let inside = match part {
        Part::Vue { setup: false } => JsFileSource::vue(),
        Part::Vue { setup: true } => JsFileSource::vue_setup(),
        Part::Svelte => JsFileSource::svelte(),
        Part::Frontmatter => JsFileSource::astro(),
        Part::Script => JsFileSource::js_module(),
    };
    let source = match (is_typescript, is_jsx) {
        (true, true) => JsFileSource::tsx(),
        (true, false) => JsFileSource::ts(),
        (false, _) => JsFileSource::js_module().with_variant(LanguageVariant::Jsx),
    };
    source.with_embedding_kind(*inside.as_embedding_kind())
}

fn read_as(text: &str, source: JsFileSource) -> Parse<AnyJsRoot> {
    let options = JsParserOptions::default().with_parse_class_parameter_decorators();
    let parsed = biome_js_parser::parse(text, source, options);
    if !parsed.has_errors() || source.is_typescript() {
        return parsed;
    }
    let with_return = source.with_embedding_kind(JsEmbeddingKind::Astro {
        frontmatter: true,
        is_class_attribute: false,
    });
    biome_js_parser::parse(text, with_return, options)
}

pub(crate) fn parsed(text: &str, source: JsFileSource) -> Result<AnyJsRoot, NotParsed> {
    LAST.with_borrow_mut(|last| {
        if let Some((known, kind, root)) = last
            && **known == *text
            && *kind == source
        {
            return root.clone();
        }
        let parsed = read_as(text, source);
        let root = NotParsed::from(&parsed).map_or_else(|| Ok(parsed.tree()), Err);
        *last = Some((text.into(), source, root.clone()));
        root
    })
}

pub(crate) fn analyzed(
    root: &AnyJsRoot,
    source: JsFileSource,
    path: &Utf8Path,
    wanted: Vec<(RuleKey, RuleOptions)>,
    mut tell: impl FnMut(&dyn AnalyzerSignal<JsLanguage>),
) {
    let enabled: Vec<RuleFilter<'_>> = wanted.iter().map(|(rule, _)| (*rule).into()).collect();
    let is_wanted = |name| wanted.iter().any(|(rule, _)| rule.rule_name() == name);
    let project = Project::of(path);
    let manifest = is_wanted(UNDECLARED).then(|| project.manifest());
    let turborepo = is_wanted("noUndeclaredEnvVars").then(|| project.turborepo());
    let reads_from_the_repository = wanted
        .iter()
        .all(|(rule, _)| rule.rule_name() == UNDECLARED);
    let mut rules = AnalyzerRules::default();
    for (rule, options) in wanted {
        rules.push_rule(rule, options);
    }
    let inside = path
        .ancestors()
        .skip(1)
        .find(|folder| reads_from_the_repository && folder.join(".git").exists())
        .and_then(|folder| path.strip_prefix(folder).ok());
    let options = AnalyzerOptions::default()
        .with_file_path(inside.unwrap_or(path))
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
    let before = parsed(text, source)?;
    let mut root = before.clone();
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
    let after = root.syntax().to_string();
    if after == text {
        return Ok(None);
    }
    let read_again = read_as(&after, source);
    let keeps_everything = !read_again.has_errors()
        && first_line_for_the_shell(&after) == first_line_for_the_shell(text)
        && comments(&read_again.tree()) == comments(&before);
    Ok(changed(text, &after, true)
        .filter(|_| keeps_everything)
        .and_then(|change| with_whole_comments(text, &before, change)))
}

fn with_whole_comments(text: &str, root: &AnyJsRoot, mut change: Change) -> Option<Change> {
    for range in comment_pieces(root).map(|piece| piece.text_range()) {
        let (start, end) = (range.start().into(), range.end().into());
        if (start + 1..end).contains(&change.start) {
            change.text.insert_str(0, text.get(start..change.start)?);
            change.start = start;
        }
        if (start + 1..end).contains(&change.end) {
            change.text.push_str(text.get(change.end..end)?);
            change.end = end;
        }
    }
    Some(change)
}

fn first_line_for_the_shell(text: &str) -> Option<&str> {
    text.trim_start_matches('\u{feff}')
        .starts_with("#!")
        .then(|| text.lines().next())?
}

fn comment_pieces(root: &AnyJsRoot) -> impl Iterator<Item = SyntaxTriviaPiece<JsLanguage>> {
    root.syntax()
        .descendants_tokens(Direction::Next)
        .flat_map(|token| {
            token
                .leading_trivia()
                .pieces()
                .chain(token.trailing_trivia().pieces())
        })
        .filter(|piece| piece.is_comments())
}

fn comments(root: &AnyJsRoot) -> Vec<String> {
    let mut found: Vec<String> = comment_pieces(root)
        .map(|piece| piece.text().to_owned())
        .collect();
    found.sort_unstable();
    found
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

fn with_changes(text: &str, changes: &[&Change]) -> String {
    let mut after = String::with_capacity(text.len());
    let mut done = 0;
    for change in changes {
        after.extend(text.get(done..change.start));
        after.push_str(&change.text);
        done = change.end;
    }
    after.extend(text.get(done..));
    after
}

fn still_parses(text: &str, root: &JsSyntaxNode, change: &Change, source: JsFileSource) -> bool {
    let Ok(start) = u32::try_from(change.start).map(TextSize::from) else {
        return false;
    };
    let around = root
        .children()
        .flat_map(|list| list.children())
        .map(|item| item.text_range_with_trivia())
        .find(|range| range.contains_inclusive(start))
        .filter(|range| usize::from(range.end()) >= change.end);
    let (from, to) = around.map_or((0, text.len()), |range| {
        (range.start().into(), range.end().into())
    });
    let moved = Change {
        start: change.start - from,
        end: change.end - from,
        ..change.clone()
    };
    text.get(from..to)
        .is_some_and(|text| !read_as(&with_changes(text, &[&moved]), source).has_errors())
}

fn drop_unreadable_fixes(
    text: &str,
    root: &JsSyntaxNode,
    source: JsFileSource,
    found: &mut [Problem],
) {
    let mut problems: Vec<&mut Problem> =
        found.iter_mut().filter(|one| one.fix.is_some()).collect();
    problems.sort_by_key(|one| one.fix.as_ref().map(|fix| (fix.start, fix.end)));
    let mut left: Vec<&mut [&mut Problem]> = problems
        .chunk_by_mut(|one, next| one.fix == next.fix)
        .collect();
    let of = |same: &[&mut Problem]| same.first().and_then(|one| one.fix.clone());
    while !left.is_empty() {
        let mut end = None;
        let mut changes = Vec::new();
        let (apart, overlapping): (Vec<_>, Vec<_>) = left.into_iter().partition(|same| {
            let Some(fix) = of(same).filter(|fix| end.is_none_or(|end| fix.start > end)) else {
                return false;
            };
            end = Some(fix.end);
            changes.push(fix);
            true
        });
        let together: Vec<&Change> = changes.iter().collect();
        if read_as(&with_changes(text, &together), source).has_errors() {
            for (same, fix) in apart.into_iter().zip(&changes) {
                if !still_parses(text, root, fix, source) {
                    for one in same {
                        one.fix = None;
                    }
                }
            }
        }
        left = overlapping;
    }
}

pub fn organizer_options(options: &Value) -> Result<OrganizeImportsOptions, String> {
    rules::read(options)
}

pub fn check_options(rule: &str, options: &Value) -> Result<(), String> {
    rules::options(rule, options).map(drop)
}

const UNDECLARED: &str = "noUndeclaredDependencies";
const ABOUT_STRICT_MODE: [&str; 2] = ["noRedundantUseStrict", "useStrictMode"];

fn as_its_package_says(text: &str, source: JsFileSource, path: &Utf8Path) -> JsFileSource {
    let is_of_commonjs = || {
        let manifest = Project::of(path).manifest();
        manifest.is_some_and(|(_, manifest)| {
            manifest
                .r#type
                .as_ref()
                .is_some_and(PackageType::is_commonjs)
        })
    };
    if !matches!(path.extension(), Some("js" | "jsx")) || !is_of_commonjs() {
        return source;
    }
    let script = source.with_module_kind(ModuleKind::Script);
    if parsed(text, script).is_ok() {
        script
    } else {
        source
    }
}

const ADDS_AN_IMPORT: &str = "noProcessGlobal";

fn starts_of_imports(root: &AnyJsRoot) -> Vec<usize> {
    root.as_js_module()
        .into_iter()
        .flat_map(|module| module.items())
        .filter(|item| matches!(item, AnyJsModuleItem::JsImport(_)))
        .map(|item| item.syntax().text_trimmed_range().start().into())
        .collect()
}

pub type ByRule = FxHashMap<&'static str, Vec<Problem>>;

#[derive(Debug, Default)]
pub struct Answer {
    pub found: ByRule,
    pub refused: Option<NotParsed>,
}

pub fn problems(
    text: &str,
    source: JsFileSource,
    path: &Utf8Path,
    asked: &[(&'static str, Value)],
) -> Answer {
    let is_about_strict_mode = |name: &str| ABOUT_STRICT_MODE.contains(&name);
    let (undeclared, others): (Vec<_>, Vec<_>) =
        asked.iter().partition(|(name, _)| *name == UNDECLARED);
    let of_package = if others.iter().any(|(name, _)| is_about_strict_mode(name)) {
        as_its_package_says(text, source, path)
    } else {
        source
    };
    let (strict_mode, others): (Vec<_>, Vec<_>) = others
        .into_iter()
        .partition(|(name, _)| of_package != source && is_about_strict_mode(name));
    let runs = [
        (others, source),
        (undeclared, source),
        (strict_mode, of_package),
    ];
    let mut answer = Answer::default();
    for (asked, source) in runs.into_iter().filter(|(asked, _)| !asked.is_empty()) {
        match problems_together(text, source, path, &asked) {
            Ok(found) => answer.found.extend(found),
            Err(refused) => _ = answer.refused.get_or_insert(refused),
        }
    }
    answer
}

#[derive(Default)]
struct OfRule {
    found: Vec<Problem>,
    repairs: Vec<Repair<JsLanguage>>,
    added: FxHashMap<usize, usize>,
    same: Vec<(usize, usize)>,
}

impl OfRule {
    fn finished(
        mut self,
        text: &str,
        root: &AnyJsRoot,
        source: JsFileSource,
        mut is_taken: impl FnMut(&Change) -> bool,
    ) -> Vec<Problem> {
        for (at, change) in repairs::changes(text, root.syntax(), self.repairs) {
            if let Some(problem) = self.found.get_mut(at) {
                problem.fix = change;
            }
        }
        for (at, first) in self.same {
            let fix = self
                .found
                .get(first)
                .and_then(|problem| problem.fix.clone());
            if let Some(problem) = self.found.get_mut(at) {
                problem.fix = fix;
            }
        }
        for problem in &mut self.found {
            problem.fix = problem.fix.take().filter(&mut is_taken);
        }
        drop_unreadable_fixes(text, root.syntax(), source, &mut self.found);
        self.found
    }
}

fn problems_together(
    text: &str,
    source: JsFileSource,
    path: &Utf8Path,
    asked: &[&(&'static str, Value)],
) -> Result<ByRule, NotParsed> {
    let root = parsed(text, source)?;
    let wanted: Vec<_> = asked
        .iter()
        .filter_map(|(name, options)| {
            Some((rules::key(name)?, rules::options(name, options).ok()?))
        })
        .collect();
    let adds_an_import = asked.iter().any(|(name, _)| *name == ADDS_AN_IMPORT);
    let imports = adds_an_import.then(|| starts_of_imports(&root));
    let mut all: FxHashMap<&'static str, OfRule> = FxHashMap::default();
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
        let Some(problem) = problem(signal, None) else {
            return;
        };
        let of_rule = all.entry(rule).or_default();
        let place = imports
            .as_ref()
            .filter(|_| *rule == ADDS_AN_IMPORT)
            .filter(|_| text.get(problem.start..problem.end) == Some("process"))
            .map(|starts| starts.partition_point(|start| *start < problem.start));
        let at = of_rule.found.len();
        if let Some(first) = place.and_then(|place| of_rule.added.get(&place)) {
            of_rule.same.push((at, *first));
        } else if let Some(action) = signal.actions(ActionFilter::rule_fix()).next() {
            if let Some(place) = place {
                _ = of_rule.added.insert(place, at);
            }
            of_rule.repairs.push(Repair {
                problem: at,
                place: diagnostic.get_span().unwrap_or_default(),
                mutation: action.mutation,
                is_safe: KEEPS_BEHAVIOUR.contains(rule)
                    && !is_a_statement_of_its_own(&root, signal),
            });
        }
        of_rule.found.push(problem);
    });
    let mut suggestions = Suggestions::new();
    let of_rules = asked.iter().filter_map(|(rule, _)| {
        let of_rule = all.remove(rule)?;
        let keeps = KEEPS_BEHAVIOUR.contains(rule);
        let is_taken = |change: &Change| keeps || suggestions.has_room_for(&change.text);
        Some((*rule, of_rule.finished(text, &root, source, is_taken)))
    });
    Ok(of_rules.collect())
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

const BLOCK: usize = 4096;

fn shared_start(before: &[u8], after: &[u8]) -> usize {
    let blocks = before
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .zip(after.as_chunks::<BLOCK>().0)
        .take_while(|(a, b)| a == b)
        .count()
        * BLOCK;
    let rest = before.iter().skip(blocks).zip(after.iter().skip(blocks));
    blocks + rest.take_while(|(a, b)| a == b).count()
}

fn shared_end(before: &[u8], after: &[u8]) -> usize {
    let blocks = before
        .rchunks_exact(BLOCK)
        .zip(after.rchunks_exact(BLOCK))
        .take_while(|(a, b)| a == b)
        .count()
        * BLOCK;
    let (before, after) = (before.iter().rev(), after.iter().rev());
    let rest = before.skip(blocks).zip(after.skip(blocks));
    blocks + rest.take_while(|(a, b)| a == b).count()
}

pub(crate) fn changed(before: &str, after: &str, is_safe: bool) -> Option<Change> {
    let mut start = shared_start(before.as_bytes(), after.as_bytes());
    while !before.is_char_boundary(start) || !after.is_char_boundary(start) {
        start -= 1;
    }
    let (old, new) = (before.get(start..)?, after.get(start..)?);
    let mut end = shared_end(old.as_bytes(), new.as_bytes());
    while !old.is_char_boundary(old.len() - end) || !new.is_char_boundary(new.len() - end) {
        end -= 1;
    }
    let old = old.get(..old.len() - end)?;
    let new = new.get(..new.len() - end)?;
    (!old.is_empty() || !new.is_empty()).then(|| Change {
        start,
        end: start + old.len(),
        text: new.to_owned(),
        is_safe,
    })
}

fn different_part<L: Language>(
    before: &SyntaxNode<L>,
    after: &SyntaxNode<L>,
) -> Option<(usize, usize, Vec<SyntaxElement<L>>)> {
    let mut old = before.children_with_tokens().collect::<Vec<_>>();
    let mut new = after.children_with_tokens().collect::<Vec<_>>();
    loop {
        let shared = old.iter().zip(&new);
        let front = shared.take_while(|(a, b)| a.key() == b.key()).count();
        let (old_rest, new_rest) = (old.get(front..)?, new.get(front..)?);
        let shared = old_rest.iter().rev().zip(new_rest.iter().rev());
        let back = shared
            .take_while(|(a, b)| (*a).clone().detach().key() == (*b).clone().detach().key())
            .count();
        let old_part = old_rest.get(..old_rest.len() - back)?;
        let new_part = new_rest.get(..new_rest.len() - back)?;
        if let ([SyntaxElement::Node(a)], [SyntaxElement::Node(b)]) = (old_part, new_part) {
            let inner = (
                a.children_with_tokens().collect(),
                b.children_with_tokens().collect(),
            );
            (old, new) = inner;
            continue;
        }
        let start = old_part.first().or_else(|| new_part.first())?;
        let start = start.text_range().start();
        let end = old_part
            .last()
            .map_or(start, |last| last.text_range().end());
        return Some((start.into(), end.into(), new_part.to_vec()));
    }
}

pub(crate) fn change_between<L: Language>(
    text: &str,
    before: &SyntaxNode<L>,
    after: &SyntaxNode<L>,
    is_safe: bool,
) -> Option<Change> {
    change_at(text, 0, before, after, is_safe)
}

pub(crate) fn change_at<L: Language>(
    text: &str,
    place: usize,
    before: &SyntaxNode<L>,
    after: &SyntaxNode<L>,
    is_safe: bool,
) -> Option<Change> {
    let (start, end, new) = different_part(before, after)?;
    let (start, end) = (place + start, place + end);
    let new: String = new.iter().map(ToString::to_string).collect();
    let mut change = changed(text.get(start..end)?, &new, is_safe)?;
    change.start += start;
    change.end += start;
    loop {
        let behind = text.get(change.end..)?.chars().next();
        let first = if change.text.is_empty() {
            text.get(change.start..)?.chars().next()
        } else if change.start == change.end {
            change.text.chars().next()
        } else {
            None
        };
        let Some(shared) = first.filter(|first| Some(*first) == behind) else {
            return Some(change);
        };
        if !change.text.is_empty() {
            change.text.drain(..shared.len_utf8());
            change.text.push(shared);
        }
        change.start += shared.len_utf8();
        change.end += shared.len_utf8();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_the_same_as_between_the_whole_texts() {
        let text = "// \u{e9}\nif (a) { b(); } else { c(); }\nfor (; a;) b();\n\
                    a[\"b\"][\"b\"] = `b`;\nconst f = () => { return -Infinity; };\n\
                    function g(a) { if (a) { return 1; } else { return 2; } }\n\
                    for (;;) { for (; a;) for (; b;) g(); }\n\
                    if (delete a.a.a) {}\ng(((a)), /** ** */ \"\\07\", new Array(1, 1, 1));\n\
                    switch (a) { case 1: case 1: default: break; }\n";
        let path = Utf8Path::new("a.js");
        let source = JsFileSource::try_from(path).unwrap();
        let root = parsed(text, source).unwrap();
        let mut seen = 0;
        for name in [
            "noDelete",
            "noOctalEscape",
            "noUnusedTemplateLiteral",
            "noUselessElse",
            "useArrayLiterals",
            "useLiteralKeys",
            "useNumberNamespace",
            "useSingleJsDocAsterisk",
            "useWhile",
        ] {
            let key = rules::key(name).unwrap();
            let options = rules::options(name, &serde_json::json!({})).unwrap();
            analyzed(&root, source, path, vec![(key, options)], |signal| {
                for action in signal.actions(ActionFilter::rule_fix()) {
                    let after = action.mutation.commit();
                    let told = change_between(text, root.syntax(), &after, true);
                    assert_eq!(told, changed(text, &after.to_string(), true), "{name}");
                    seen += 1;
                }
            });
        }
        assert!(seen > 9, "{seen}");
    }

    #[test]
    fn the_same_text_is_read_again_for_another_kind_of_file() {
        let text = "type Shop = 1;\nfor (; open;) sell();\n";
        let found = |name: &str| {
            let path = Utf8Path::new(name);
            let source = JsFileSource::try_from(path).unwrap();
            let options = serde_json::json!({});
            let answer = problems(text, source, path, &[("useWhile", options)]);
            assert_eq!(answer.refused.is_some(), name == "a.js");
            answer.found.get("useWhile").map(Vec::len)
        };
        assert_eq!(found("a.ts"), Some(1));
        assert_eq!(found("a.js"), None);
        assert_eq!(found("a.ts"), Some(1));
    }

    #[test]
    fn a_parent_that_is_assigned_again_is_not_offered_for_super() {
        let path = Utf8Path::new("a.js");
        let source = source_of(path).unwrap();
        let class = "class Till extends Shop {\n  static open() { return super.desk; }\n}\n";
        for (before, after, is_offered) in [
            ("import Shop from \"shop\";\n", "", true),
            ("let Shop = class {};\n", "", true),
            ("class Shop {}\n", "{ let Shop; Shop = 1; }\n", true),
            ("let Shop = class {};\n", "Shop = null;\n", false),
            ("let Shop;\nShop = class {};\n", "", false),
            ("class Shop {}\n", "function f() { [Shop] = [1]; }\n", false),
        ] {
            let text = format!("{before}{class}{after}");
            let options = serde_json::json!({});
            let mut answer = problems(&text, source, path, &[("noThisInStatic", options)]);
            let found = answer.found.remove("noThisInStatic").unwrap();
            assert_eq!(found.len(), 1, "{text}");
            let offered = found[0].fix.as_ref().map(|fix| fix.text.as_str());
            assert_eq!(offered, is_offered.then_some("Shop"), "{text}");
        }
    }
}
