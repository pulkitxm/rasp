use std::{
    cell::{Cell, OnceCell, RefCell},
    ffi::OsStr,
    path::Path,
    rc::Rc,
    sync::Arc,
};

use rustc_hash::{FxHashMap, FxHashSet};

use oxc_allocator::{Allocator, ArenaBox};
use oxc_diagnostics::OxcDiagnostic;
use oxc_parser::Token;
use oxc_semantic::{NodeId, ReferenceId, Semantic, SymbolId};
use oxc_span::SourceType;
use rasp_biome_rules::NotParsed;

use crate::{
    AllowWarnDeny, FrameworkFlags,
    config::{
        LintConfig, LintPlugins, OxlintEnv, OxlintGlobals, OxlintSettings,
        plugins::plugin_display_name,
    },
    disable_directives::{
        DisableDirectives, DisableDirectivesBuilder, create_unused_directives_messages,
    },
    fixer::{FixKind, Message},
    frameworks::FrameworkOptions,
    loader::{HTML_EXTENSIONS, beside_scripts},
    module_record::ModuleRecord,
    options::LintOptions,
    rules::RuleEnum,
    utils::{ReactCompilerEnvOptions, ReactCompilerResults},
};

#[cfg(not(test))]
use crate::frameworks::{
    has_jest_imports, has_vitest_imports, is_jestlike_file, is_vitestlike_file,
};

use super::LintContext;

/// Stores shared information about a script block being linted.
pub struct ContextSubHost<'a> {
    /// Semantic information about the file being linted, which includes scopes, symbols and AST nodes.
    /// See [`Semantic`].
    pub(super) semantic: Semantic<'a>,
    /// Cross module information.
    pub(super) module_record: Arc<ModuleRecord>,
    /// Information about specific rules that should be disabled or enabled, via comment directives like
    /// `eslint-disable` or `eslint-disable-next-line`.
    pub(super) disable_directives: DisableDirectives,
    // Specific framework options, for example, whether the context is inside `<script setup>` in Vue files.
    pub(super) framework_options: FrameworkOptions,
    /// Parser tokens collected during parsing.
    /// Empty if parsing failed, or tokens are disabled (no JS plugins).
    pub(super) parser_tokens: ArenaBox<'a, [Token]>,
    /// The source text offset of the sub host
    pub(super) source_text_offset: u32,
    pub(super) not_for_biome: OnceCell<Option<NotParsed>>,
    pub(super) file_text: &'a str,
}

impl<'a> ContextSubHost<'a> {
    #[cfg(all(target_pointer_width = "64", target_endian = "little"))]
    pub(crate) fn source_text_offset(&self) -> u32 {
        self.source_text_offset
    }

    /// # Panics
    /// If `semantic.cfg()` is `None`.
    pub fn new(
        semantic: Semantic<'a>,
        module_record: Arc<ModuleRecord>,
        source_text_offset: u32,
        options: ContextSubHostOptions<'a>,
    ) -> Self {
        // We should always check for `semantic.cfg()` being `Some` since we depend on it and it is
        // unwrapped without any runtime checks after construction.
        assert!(
            semantic.cfg().is_some(),
            "`LintContext` depends on `Semantic::cfg`, Build your semantic with cfg enabled(`SemanticBuilder::with_cfg`)."
        );

        let disable_directives = DisableDirectivesBuilder::new()
            .with_respect_eslint_disable_directives(options.respect_eslint_disable_directives)
            .build(semantic.source_text(), semantic.comments());

        Self {
            not_for_biome: OnceCell::new(),
            semantic,
            module_record,
            source_text_offset,
            disable_directives,
            framework_options: options.framework_options,
            parser_tokens: options.parser_tokens,
            file_text: options.file_text,
        }
    }

    /// Shared reference to the [`Semantic`] analysis
    #[inline]
    pub fn semantic(&self) -> &Semantic<'a> {
        &self.semantic
    }

    /// Shared reference to the [`FrameworkOptions`]
    pub fn framework_options(&self) -> FrameworkOptions {
        self.framework_options
    }

    /// Source text of this script block.
    #[inline]
    pub fn source_text(&self) -> &'a str {
        self.semantic.source_text()
    }
}

#[non_exhaustive]
pub struct ContextSubHostOptions<'a> {
    pub framework_options: FrameworkOptions,
    pub parser_tokens: ArenaBox<'a, [Token]>,
    pub respect_eslint_disable_directives: bool,
    pub file_text: &'a str,
}

impl Default for ContextSubHostOptions<'_> {
    fn default() -> Self {
        Self {
            framework_options: FrameworkOptions::Default,
            parser_tokens: ArenaBox::new_empty_boxed_slice(),
            respect_eslint_disable_directives: true,
            file_text: "",
        }
    }
}

/// Stores shared information about a file being linted.
///
/// When linting a file, there are a number of shared resources that are
/// independent of the rule being linted. [`ContextHost`] stores this context
/// subset. When a lint rule is run, a [`LintContext`] with rule-specific
/// information is spawned using [`ContextHost::spawn`].
///
/// ## API Encapsulation
///
/// In most cases, lint rules should be interacting with a [`LintContext`].  The
/// only current exception to this is
/// [should_run](`crate::rule::Rule::should_run`). Just before a file is linted,
/// rules are filtered out based on that method. Creating a [`LintContext`] for
/// rules that would never get run is a waste of resources, so they must use
/// [`ContextHost`].
///
/// ## References
/// - [Flyweight Pattern](https://en.wikipedia.org/wiki/Flyweight_pattern)
#[must_use]
#[non_exhaustive]
pub struct ContextHost<'a> {
    /// A file can have multiple script entries.
    /// Some rules (like vue) need the information of the other entries.
    pub(super) sub_hosts: Vec<ContextSubHost<'a>>,
    /// Allocator that owns the parsed AST and related semantic data.
    pub(super) allocator: &'a Allocator,
    /// The current index which will be linted.
    current_sub_host_index: Cell<usize>,
    /// Diagnostics reported by the linter.
    ///
    /// Contains diagnostics for all rules across a single file.
    diagnostics: RefCell<Vec<Message>>,
    /// Whether or not to apply code fixes during linting. Defaults to
    /// [`FixKind::None`] (no fixing).
    ///
    /// Set via the `--fix`, `--fix-suggestions`, and `--fix-dangerously` CLI
    /// flags.
    pub(crate) fix: FixKind,
    /// Path to the file being linted.
    pub(super) file_path: Box<Path>,
    /// Extension of the file being linted.
    file_extension: Option<Box<OsStr>>,
    /// Global linter configuration, such as globals to include and the target
    /// environments, and other settings.
    pub(super) config: Arc<LintConfig>,
    /// Front-end frameworks that might be in use in the target file.
    pub(super) frameworks: FrameworkFlags,
    /// If true, the linter will create "ignore this section / line" fixes for all diagnostics
    with_ignore_fixes: bool,
    /// Lazily-computed shared result of the React Compiler lint run, reused by
    /// every rule in the React Compiler family (`react/hooks`, `react/refs`, …).
    /// Stays empty until the first such rule runs on this file.
    pub(super) react_compiler_results: OnceCell<ReactCompilerResults>,
    /// Answers that a rule finds for a whole chain of nodes at its first node
    /// and gives at each later one. See [`ChainAnswers`].
    chain_answers: RefCell<ChainAnswers>,
    page_names: OnceCell<Option<PageNames>>,
    written_beside: OnceCell<FxHashSet<String>>,
    /// Config-derived environment additions for that shared run (from the
    /// `react/capitalized-calls` rule's options).
    react_compiler_env_options: ReactCompilerEnvOptions,
}

pub struct PageNames {
    declared: FxHashSet<String>,
    read: FxHashSet<String>,
}

const DECLARING: [&str; 5] = ["class", "const", "function", "let", "var"];

fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let is_outside = |c: char| !(c.is_alphanumeric() || matches!(c, '_' | '$'));
    let mut next = 0;
    let parts = text.split_inclusive(is_outside).map(move |part| {
        let at = next;
        next += part.len();
        (at, part.trim_end_matches(is_outside))
    });
    parts.filter(|(_, word)| !word.is_empty())
}

fn declared_in(text: &str) -> Vec<&str> {
    let mut is_named = false;
    let mut found = Vec::new();
    for (at, word) in words(text) {
        let after = text[at + word.len()..].trim_start();
        let is_set = after.starts_with('=')
            && !["==", "=>"].iter().any(|other| after.starts_with(other))
            && !text[..at].trim_end().ends_with('.');
        if is_named || is_set {
            found.push(word);
        }
        is_named = DECLARING.contains(&word);
    }
    found
}

fn written_in(text: &str) -> impl Iterator<Item = (usize, &str)> {
    words(text).filter(|(at, word)| {
        let before = text[..*at].trim_end();
        let after = text[at + word.len()..].trim_start();
        let steps = ["++", "--"];
        let sign = ["<<", ">>>", ">>"]
            .iter()
            .find_map(|shift| after.strip_prefix(shift))
            .unwrap_or_else(|| after.trim_start_matches(|c: char| "+-*/%&|^?".contains(c)));
        let is_set = sign.starts_with('=')
            && !["==", "=>"].iter().any(|other| sign.starts_with(other))
            && !before.ends_with('.');
        is_set || steps.iter().any(|step| before.ends_with(step) || after.starts_with(step))
    })
}

fn written_in_a_page(scripts: &[ContextSubHost<'_>]) -> FxHashSet<String> {
    let mut written = FxHashSet::default();
    for script in scripts {
        let scoping = script.semantic.scoping();
        for (name, ids) in scoping.root_unresolved_references() {
            if ids.iter().any(|id| scoping.get_reference(*id).is_write()) {
                written.insert(name.to_string());
            }
        }
    }
    let file_text = scripts.first().map_or("", |script| script.file_text);
    let read: FxHashSet<u32> = scripts.iter().map(|script| script.source_text_offset).collect();
    let (handlers, unread) = beside_scripts(file_text, |start| read.contains(&start));
    let texts = handlers.into_iter().chain(unread);
    written.extend(texts.flat_map(written_in).map(|(_, name)| name.to_string()));
    written
}

fn around_scripts<'t>(scripts: &[ContextSubHost<'t>]) -> Vec<&'t str> {
    let mut rest = scripts.first().map_or("", |script| script.file_text);
    let mut parts = Vec::new();
    for script in scripts.iter().rev() {
        let start = script.source_text_offset as usize;
        let end = start + script.semantic.source_text().len();
        parts.extend(rest.get(end..));
        rest = rest.get(..start).unwrap_or(rest);
    }
    parts.push(rest);
    parts
}

fn written_around(scripts: &[ContextSubHost<'_>]) -> FxHashSet<String> {
    let is_an_attribute = |rest: &str| {
        let value = rest.strip_prefix('=');
        value.is_some_and(|value| value.starts_with(['{', '"', '\'', '`']))
    };
    let parts = around_scripts(scripts).into_iter();
    let written = parts.flat_map(|part| {
        written_in(part)
            .filter(move |(at, name)| !is_an_attribute(&part[at + name.len()..]))
            .map(|(_, name)| name.to_string())
    });
    written.collect()
}

fn named_around(scripts: &[ContextSubHost<'_>]) -> FxHashSet<String> {
    let markup = around_scripts(scripts).into_iter().flat_map(words);
    let mut named: FxHashSet<String> = markup.map(|(_, word)| word.to_string()).collect();
    for script in scripts {
        let others = script.semantic.scoping().root_unresolved_references().keys();
        named.extend(others.map(ToString::to_string));
        let exports = script.module_record.local_export_entries.iter();
        named.extend(exports.filter_map(|entry| entry.local_name.name().map(ToString::to_string)));
    }
    named
}

impl PageNames {
    fn of(scripts: &[ContextSubHost<'_>]) -> Self {
        let mut names = Self { declared: FxHashSet::default(), read: FxHashSet::default() };
        for script in scripts {
            let scoping = script.semantic.scoping();
            let is_read = |ids: &[ReferenceId]| {
                ids.iter().any(|id| {
                    let reference = scoping.get_reference(*id);
                    reference.is_read() && !reference.is_write()
                })
            };
            for (name, ids) in scoping.root_unresolved_references() {
                if is_read(ids) {
                    names.read.insert(name.to_string());
                }
            }
            if !script.semantic.source_type().is_module() {
                let bindings = scoping.get_bindings(scoping.root_scope_id());
                names.declared.extend(bindings.keys().map(ToString::to_string));
            }
        }
        let file_text = scripts.first().map_or("", |script| script.file_text);
        let read: FxHashSet<u32> = scripts.iter().map(|script| script.source_text_offset).collect();
        let (handlers, unread) = beside_scripts(file_text, |start| read.contains(&start));
        for text in &unread {
            names.declared.extend(declared_in(text).into_iter().map(ToString::to_string));
        }
        let read = handlers.iter().chain(&unread).flat_map(|text| words(text));
        names.read.extend(read.map(|(_, word)| word.to_string()));
        names
    }

    pub fn declares(&self, name: &str) -> bool {
        self.declared.contains(name)
    }

    pub fn reads(&self, name: &str) -> bool {
        self.read.contains(name)
    }
}

/// A rule runs once per node. When the answer for one node of a chain needs the
/// rest of the chain, asking again at every node takes time that grows with the
/// square of the chain, so the first node answers for all of them.
///
/// Keys hold the index of the sub host, because node ids are per script.
#[derive(Default)]
struct ChainAnswers {
    constant_left_sides: FxHashMap<(usize, NodeId), bool>,
    diagnostics: FxHashMap<(&'static str, usize, NodeId), Vec<OxcDiagnostic>>,
}

impl std::fmt::Debug for ContextHost<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContextHost").field("file_path", &self.file_path).finish_non_exhaustive()
    }
}

impl<'a> ContextHost<'a> {
    /// # Panics
    /// If `sub_hosts` is empty.
    pub fn new<P: AsRef<Path>>(
        file_path: P,
        sub_hosts: Vec<ContextSubHost<'a>>,
        allocator: &'a Allocator,
        options: LintOptions,
        config: Arc<LintConfig>,
    ) -> Self {
        const DIAGNOSTICS_INITIAL_CAPACITY: usize = 16;

        assert!(
            !sub_hosts.is_empty(),
            "ContextHost requires at least one ContextSubHost to be analyzed"
        );

        let file_path = file_path.as_ref().to_path_buf().into_boxed_path();
        let file_extension =
            file_path.extension().map(|ext| ext.to_ascii_lowercase().into_boxed_os_str());

        Self {
            sub_hosts,
            allocator,
            current_sub_host_index: Cell::new(0),
            diagnostics: RefCell::new(Vec::with_capacity(DIAGNOSTICS_INITIAL_CAPACITY)),
            fix: options.fix,
            file_path,
            file_extension,
            config,
            frameworks: options.framework_hints,
            with_ignore_fixes: options.with_ignore_fixes,
            react_compiler_results: OnceCell::new(),
            chain_answers: RefCell::default(),
            page_names: OnceCell::new(),
            written_beside: OnceCell::new(),
            react_compiler_env_options: ReactCompilerEnvOptions::default(),
        }
        .sniff_for_frameworks()
    }

    /// Set the config-derived environment additions for the shared React
    /// Compiler run. Must happen before the first React Compiler family rule
    /// runs on this file.
    pub fn with_react_compiler_env_options(mut self, env_options: ReactCompilerEnvOptions) -> Self {
        self.react_compiler_env_options = env_options;
        self
    }

    /// Config-derived environment additions for the shared React Compiler run.
    pub(crate) fn react_compiler_env_options(&self) -> &ReactCompilerEnvOptions {
        &self.react_compiler_env_options
    }

    /// The current [`ContextSubHost`]
    pub fn current_sub_host(&self) -> &ContextSubHost<'a> {
        &self.sub_hosts[self.current_sub_host_index.get()]
    }

    /// Allocator that owns the parsed AST and semantic data.
    #[inline]
    pub fn allocator(&self) -> &'a Allocator {
        self.allocator
    }

    /// Get mutable reference to the current [`ContextSubHost`]
    fn current_sub_host_mut(&mut self) -> &mut ContextSubHost<'a> {
        &mut self.sub_hosts[self.current_sub_host_index.get()]
    }

    // Whether the current sub host is the first one.
    pub fn is_first_sub_host(&self) -> bool {
        self.current_sub_host_index.get() == 0
    }

    /// Shared reference to the [`Semantic`] analysis of current script block.
    #[inline]
    pub fn semantic(&self) -> &Semantic<'a> {
        &self.current_sub_host().semantic
    }

    /// Mutable reference to the [`Semantic`] analysis of current script block.
    #[inline]
    pub fn semantic_mut(&mut self) -> &mut Semantic<'a> {
        &mut self.current_sub_host_mut().semantic
    }

    /// Shared reference to the [`ModuleRecord`] of the current script block.
    #[inline]
    pub fn module_record(&self) -> &ModuleRecord {
        &self.current_sub_host().module_record
    }

    /// Shared reference to the [`DisableDirectives`] of the current script block.
    pub fn disable_directives(&self) -> &DisableDirectives {
        &self.current_sub_host().disable_directives
    }

    /// Shared reference to the parser tokens collected for this script block.
    pub fn parser_tokens(&self) -> &[Token] {
        &self.current_sub_host().parser_tokens[..]
    }

    /// Mutable reference to the parser tokens collected for this script block.
    pub fn parser_tokens_mut(&mut self) -> &mut ArenaBox<'a, [Token]> {
        &mut self.current_sub_host_mut().parser_tokens
    }

    /// Path to the file being linted.
    ///
    /// When created from a [`LintService`](`crate::service::LintService`), this
    /// will be an absolute path.
    #[inline]
    pub fn file_path(&self) -> &Path {
        &self.file_path
    }

    /// Extension of the file currently being linted, without the leading dot.
    #[inline]
    pub fn file_extension(&self) -> Option<&OsStr> {
        self.file_extension.as_deref()
    }

    /// The source type of the file being linted, e.g. JavaScript, TypeScript,
    /// CJS, ESM, etc.
    #[inline]
    pub fn source_type(&self) -> &SourceType {
        self.semantic().source_type()
    }

    #[inline]
    pub fn plugins(&self) -> LintPlugins {
        self.config.plugins
    }

    #[inline]
    pub fn settings(&self) -> &OxlintSettings {
        &self.config.settings
    }

    #[inline]
    pub fn globals(&self) -> &OxlintGlobals {
        &self.config.globals
    }

    #[inline]
    pub fn env(&self) -> &OxlintEnv {
        &self.config.env
    }

    #[inline]
    pub fn source_text(&self) -> &'a str {
        self.current_sub_host().source_text()
    }

    /// Add a diagnostic message to the end of the list of diagnostics. Can be used
    /// by any rule to report issues.
    #[inline]
    pub(crate) fn push_diagnostic(&self, mut diagnostic: Message) {
        if self.with_ignore_fixes {
            let source_text = self.source_text();
            diagnostic.add_ignore_fix(self.current_sub_host().source_text_offset, source_text);
        }
        if self.current_sub_host().source_text_offset != 0 {
            diagnostic.move_offset(self.current_sub_host().source_text_offset);
        }
        self.diagnostics.borrow_mut().push(diagnostic);
    }

    // Append a list of diagnostics. Only used in report_unused_directives.
    fn append_diagnostics(&self, mut diagnostics: Vec<Message>) {
        if self.with_ignore_fixes {
            let source_text = self.source_text();
            for diagnostic in &mut diagnostics {
                diagnostic.add_ignore_fix(self.current_sub_host().source_text_offset, source_text);
            }
        }
        if self.current_sub_host().source_text_offset != 0 {
            let offset = self.current_sub_host().source_text_offset;
            for diagnostic in &mut diagnostics {
                diagnostic.move_offset(offset);
            }
        }
        self.diagnostics.borrow_mut().extend(diagnostics);
    }

    /// Remember whether the left side of the logical expression `node_id` is constant.
    pub(crate) fn set_constant_left_side(&self, node_id: NodeId, is_constant: bool) {
        let key = (self.current_sub_host_index.get(), node_id);
        self.chain_answers.borrow_mut().constant_left_sides.insert(key, is_constant);
    }

    pub(crate) fn constant_left_side(&self, node_id: NodeId) -> Option<bool> {
        let key = (self.current_sub_host_index.get(), node_id);
        self.chain_answers.borrow().constant_left_sides.get(&key).copied()
    }

    /// Remember what `rule` has to report when it reaches `node_id`.
    pub(crate) fn set_chain_diagnostics(
        &self,
        rule: &'static str,
        node_id: NodeId,
        diagnostics: Vec<OxcDiagnostic>,
    ) {
        let key = (rule, self.current_sub_host_index.get(), node_id);
        self.chain_answers.borrow_mut().diagnostics.insert(key, diagnostics);
    }

    pub(crate) fn take_chain_diagnostics(
        &self,
        rule: &'static str,
        node_id: NodeId,
    ) -> Option<Vec<OxcDiagnostic>> {
        let key = (rule, self.current_sub_host_index.get(), node_id);
        self.chain_answers.borrow_mut().diagnostics.remove(&key)
    }

    pub fn rewind_sub_hosts(&self) {
        self.current_sub_host_index.set(0);
    }

    pub fn next_sub_host(&self) -> bool {
        let next_index = self.current_sub_host_index.get() + 1;
        if next_index < self.sub_hosts.len() {
            self.current_sub_host_index.set(next_index);
            true
        } else {
            false
        }
    }

    /// report unused enable/disable directives, add these as Messages to diagnostics
    pub fn report_unused_directives(&self, severity: AllowWarnDeny) {
        self.append_diagnostics(create_unused_directives_messages(
            self.disable_directives(),
            severity,
            Some((self.fix, self.source_text())),
        ));
    }

    /// Take ownership of all diagnostics collected during linting.
    pub fn take_diagnostics(&self) -> Vec<Message> {
        // NOTE: diagnostics are only ever borrowed here and in push_diagnostic, append_diagnostics.
        // The latter drops the reference as soon as the function returns, so
        // this should never panic.
        let mut messages = self.diagnostics.borrow_mut();
        std::mem::take(&mut *messages)
    }

    /// Take ownership of the disable directives from the first sub host.
    /// This consumes the `ContextHost`.
    ///
    /// # Panics
    /// Panics if `sub_hosts` contains more than one sub host.
    pub fn into_disable_directives(self) -> Option<DisableDirectives> {
        assert!(
            self.sub_hosts.len() <= 1,
            "into_disable_directives expects at most one sub host, but found {}",
            self.sub_hosts.len()
        );
        self.sub_hosts.into_iter().next().map(|sub_host| sub_host.disable_directives)
    }

    #[cfg(debug_assertions)]
    pub fn get_diagnostics(&self, cb: impl FnOnce(&mut Vec<Message>)) {
        cb(self.diagnostics.borrow_mut().as_mut());
    }

    #[cfg(debug_assertions)]
    pub fn diagnostic_count(&self) -> usize {
        self.diagnostics.borrow().len()
    }

    /// Creates a new [`LintContext`] for a specific rule.
    pub fn spawn(self: Rc<Self>, rule: &RuleEnum, severity: AllowWarnDeny) -> LintContext<'a> {
        let rule_name = rule.name();
        let plugin_name = rule.plugin_name();

        LintContext {
            parent: self,
            current_rule_name: rule_name,
            current_plugin_name: plugin_name,
            current_plugin_display_name: plugin_display_name(plugin_name),
            #[cfg(debug_assertions)]
            current_rule_fix_capabilities: rule.fix(),
            severity: severity.into(),
        }
    }

    /// Run one native rule's callbacks for allocation profiling, without linter setup or teardown.
    ///
    /// Uses the same eligibility and AST type filters as the regular rule runner.
    #[cfg(feature = "track_allocations")]
    pub fn run_rule_for_allocations(self: Rc<Self>, rule: &RuleEnum, severity: AllowWarnDeny) {
        let run_info = rule.run_info();
        let ast_types = rule.types_info();
        if rule.is_tsgolint_rule()
            || (run_info == crate::RuleRunFunctionsImplemented::Run
                && ast_types.is_some_and(|types| !self.semantic().nodes().contains_any(types)))
            || !rule.should_run(&self)
        {
            return;
        }

        let ctx = self.spawn(rule, severity);
        if run_info.is_run_once_implemented() {
            rule.run_once::<false>(&ctx, None);
        }
        if run_info.is_run_implemented() {
            for node in ctx.nodes() {
                if ast_types.is_none_or(|types| types.has(node.kind().ty())) {
                    rule.run::<false>(node, &ctx, None);
                }
            }
        }
    }

    /// Creates a new [`LintContext`] for testing purposes only.
    #[cfg(test)]
    pub(crate) fn spawn_for_test(self: Rc<Self>) -> LintContext<'a> {
        LintContext {
            parent: Rc::clone(&self),
            current_rule_name: "",
            current_plugin_name: "eslint",
            current_plugin_display_name: "eslint",
            #[cfg(debug_assertions)]
            current_rule_fix_capabilities: crate::rule::RuleFixMeta::None,
            severity: oxc_diagnostics::Severity::Warning,
        }
    }

    /// Inspect the target file for clues about what frameworks are being used.
    /// Should only be called once immediately after construction.
    ///
    /// Before invocation, `self.frameworks` contains hints obtained at the
    /// project level. For example, Oxlint may (eventually) search for a
    /// `package.json`` and look for relevant dependencies. This method builds
    /// on top of those hints, providing a more granular understanding of the
    /// frameworks in use.
    #[cfg(not(test))]
    fn sniff_for_frameworks(mut self) -> Self {
        if self.plugins().has_test() {
            let vitest_like =
                is_vitestlike_file(&self.file_path) || has_vitest_imports(self.module_record());
            let jest_like =
                is_jestlike_file(&self.file_path) || has_jest_imports(self.module_record());

            self.frameworks.set(FrameworkFlags::Vitest, vitest_like);
            self.frameworks.set(FrameworkFlags::Jest, jest_like);
        }

        self
    }

    /// Currently Oxlint isn't searching if Jest or Vitest is in `package.json`.
    /// Once the method read the `package.json` we can discard this conditional flag,
    /// and rely on the tester to create the correct `package.json` to have a reliable
    /// sniff method.
    #[cfg(test)]
    fn sniff_for_frameworks(mut self) -> Self {
        if self.plugins().has_test() {
            self.frameworks.set(FrameworkFlags::Vitest, self.plugins().has_vitest());

            self.frameworks.set(FrameworkFlags::Jest, self.plugins().has_jest());
        }

        self
    }

    /// Returns the framework hints for the target file.
    #[inline]
    pub fn frameworks(&self) -> FrameworkFlags {
        self.frameworks
    }

    pub fn frameworks_options(&self) -> FrameworkOptions {
        self.current_sub_host().framework_options
    }

    pub fn page_names(&self) -> Option<&PageNames> {
        let names = self.page_names.get_or_init(|| {
            let extension = self.file_extension()?.to_str()?;
            HTML_EXTENSIONS.contains(&extension).then(|| PageNames::of(&self.sub_hosts))
        });
        names.as_ref()
    }

    pub fn may_be_written_beside_its_script(&self, symbol: SymbolId) -> bool {
        let script = self.current_sub_host();
        let scoping = script.semantic.scoping();
        if script.semantic.source_text().len() == script.file_text.len()
            || scoping.symbol_scope_id(symbol) != scoping.root_scope_id()
        {
            return false;
        }
        let extension = self.file_extension().and_then(|extension| extension.to_str());
        let written = |find: fn(&[ContextSubHost<'_>]) -> FxHashSet<String>| {
            let names = self.written_beside.get_or_init(|| find(&self.sub_hosts));
            names.contains(scoping.symbol_name(symbol))
        };
        match extension {
            Some("vue" | "svelte") => written(named_around),
            Some("astro") => written(written_around),
            Some(extension) if HTML_EXTENSIONS.contains(&extension) => {
                !script.semantic.source_type().is_module() && written(written_in_a_page)
            }
            _ => false,
        }
    }

    pub fn other_file_hosts(&self) -> Vec<&ContextSubHost<'a>> {
        self.sub_hosts
            .iter()
            .enumerate()
            .filter(|&(index, _)| index != self.current_sub_host_index.get())
            .map(|(_, sub_host)| sub_host)
            .collect()
    }
}

impl<'a> From<ContextHost<'a>> for Vec<Message> {
    fn from(ctx_host: ContextHost<'a>) -> Self {
        ctx_host.diagnostics.into_inner()
    }
}
