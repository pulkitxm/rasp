use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use crate::budget::{Budget, Limit};
use crate::config::{CodeStyle, Config, EndOfLine};
use crate::ext::Flow;
use crate::kind::{COMMENTS, ERROR_ELEMENT, FILE, Kind, KindSet, PROPERTY_ACCESSOR, SEMICOLON};
use crate::meaning::{Change, difference};
use crate::parser::{TOO_COMPLEX, parse_within};
use crate::rules::{self, Definition};
use crate::stack;
use crate::suppression::{Suppressions, Verdict};
use crate::tree::{Node, Tree, utf16_len};

const MAX_FORMAT_RUNS: usize = 3;
const MAX_SETTLE_RUNS: usize = 10;
const MAX_TREE_DEPTH: usize = 20_000;
const LARGE_NODE: usize = 32 << 10;
const CHECK_EVERY: usize = 16;
const DEEP: usize = 500;
const MOST_CRASHED_RULES: usize = 4;
const MOST_ROUNDS: usize = 5;
const RISKY: &[&str] = &[
    "ktlint_standard_string-template-indent",
    "ktlint_standard_function-expression-body",
    "ktlint_standard_multiline-expression-wrapping",
    "ktlint_standard_annotation",
    "ktlint_standard_multiline-if-else",
    "ktlint_standard_if-else-bracing",
    "ktlint_standard_no-unused-imports",
    "ktlint_standard_lambda-return",
    "ktlint_standard_unary-op-spacing",
    "ktlint_standard_class-signature",
    "ktlint_standard_no-unit-return",
    "ktlint_standard_no-empty-class-body",
    "ktlint_standard_string-template",
    "ktlint_standard_curly-spacing",
    "ktlint_standard_function-start-of-body-spacing",
    "ktlint_standard_modifier-order",
    "ktlint_standard_annotation-ordering",
    "ktlint_standard_colon-spacing",
    WHEN_ENTRY_BRACING,
];
const WHEN_ENTRY_BRACING: &str = "ktlint_standard_when-entry-bracing";
const TRY_SPACING: &str = "ktlint_standard_try-catch-finally-spacing";
const INVALID: &str = "The ktlint rules would turn this file into code that is not valid Kotlin";
const UNREADABLE: &str = "The ktlint rules would give code they cannot format again";
const CHANGED: &str = "The ktlint rules would change what the code in this file does";

static COMMENT_BEFORE_HANDLER: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?://[^\n]*\n|\*/)\s*(?:catch|finally)\b").ok());

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub line: usize,
    pub column: usize,
    pub rule: &'static str,
    pub message: Cow<'static, str>,
    pub fixable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub line: usize,
    pub column: usize,
    pub rule: Option<&'static str>,
    pub limit: Option<Limit>,
    pub message: String,
}

type Fixing = BTreeSet<&'static str>;

#[derive(Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "every flag is one thing a rule asks of the run"
)]
pub struct Emitter {
    autocorrect: bool,
    rule: &'static str,
    fixed: bool,
    fixing: Fixing,
    stopped: bool,
    idle: bool,
    held: bool,
    kept: bool,
    raw: Vec<Raw>,
    seen: Option<HashSet<(usize, &'static str, Cow<'static, str>)>>,
    budget: Budget,
}

#[derive(Debug)]
struct Raw {
    offset: usize,
    rule: &'static str,
    message: Cow<'static, str>,
    fixable: bool,
}

impl Emitter {
    #[must_use]
    pub fn emit(&mut self, offset: usize, message: impl Into<Cow<'static, str>>) -> bool {
        self.push(offset, message.into(), !self.held && !self.kept);
        let fix = self.autocorrect && !self.held && self.budget.check(0).is_ok();
        if fix {
            self.fixed = true;
            _ = self.fixing.insert(self.rule);
        }
        fix
    }

    pub const fn hold(&mut self, held: bool) {
        self.held = held;
    }

    #[must_use]
    pub fn emit_unless(
        &mut self,
        held: bool,
        offset: usize,
        message: impl Into<Cow<'static, str>>,
    ) -> bool {
        self.held = held;
        let fix = self.emit(offset, message);
        self.held = false;
        fix
    }

    pub const fn is_fixing(&self) -> bool {
        self.autocorrect
    }

    pub fn report(&mut self, offset: usize, message: impl Into<Cow<'static, str>>) {
        self.push(offset, message.into(), false);
    }

    fn push(&mut self, offset: usize, message: Cow<'static, str>, fixable: bool) {
        let repeated = self
            .seen
            .as_mut()
            .is_some_and(|seen| !seen.insert((offset, self.rule, message.clone())));
        if !self.autocorrect && !repeated {
            self.raw.push(Raw {
                offset,
                rule: self.rule,
                message,
                fixable,
            });
        }
    }

    pub const fn drops_repeats(&self) -> bool {
        self.seen.is_some()
    }

    const fn memory(&self) -> usize {
        self.raw.capacity() * 2 * size_of::<Raw>()
    }

    pub const fn stop(&mut self) {
        self.stopped = true;
    }
}

pub trait Rule {
    fn kinds(&self) -> KindSet {
        KindSet::ALL
    }

    fn kinds_after(&self) -> KindSet {
        KindSet::ALL
    }

    fn before_first_node(&mut self, config: &Config) {
        let _ = config;
    }

    fn before_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let _ = (tree, node);
        emitter.idle = true;
        Ok(())
    }

    fn after_visit(&mut self, tree: &mut Tree, node: Node, emitter: &mut Emitter) -> Flow {
        let _ = (tree, node);
        emitter.idle = true;
        Ok(())
    }

    fn after_last_node(&mut self, tree: &mut Tree, emitter: &mut Emitter) -> Flow {
        let _ = (tree, emitter);
        Ok(())
    }
}

struct Locator {
    line_starts: Vec<usize>,
    end: usize,
}

impl Locator {
    fn new(text: &str) -> Self {
        let mut line_starts = vec![0];
        let mut offset = 0;
        for line in text.split_inclusive('\n') {
            offset += utf16_len(line);
            if line.ends_with('\n') {
                line_starts.push(offset);
            }
        }
        let at_end = line_starts.last() == Some(&offset);
        Self {
            line_starts,
            end: offset + usize::from(at_end),
        }
    }

    fn locate(&self, offset: usize) -> (usize, usize) {
        if offset >= self.end {
            return (1, 1);
        }
        let line = self.line_starts.partition_point(|start| *start <= offset);
        let start = self.line_starts.get(line - 1).copied().unwrap_or(0);
        (line, offset - start + 1)
    }
}

struct Active {
    id: &'static str,
    ignores_suppressions: bool,
    rule: Box<dyn Rule>,
}

enum Broken {
    Rule {
        rule: &'static str,
        offset: Option<usize>,
    },
    Limit(Limit),
}

type Mask = u128;

const _: () = assert!(rules::all().len() <= Mask::BITS as usize);

#[derive(Clone, Copy, Default)]
struct Masks {
    before: Mask,
    after: Mask,
}

impl Masks {
    const fn at(self, phase: Phase) -> Mask {
        match phase {
            Phase::Before => self.before,
            Phase::After => self.after,
        }
    }

    const fn at_mut(&mut self, phase: Phase) -> &mut Mask {
        match phase {
            Phase::Before => &mut self.before,
            Phase::After => &mut self.after,
        }
    }
}

struct Interests {
    everywhere: Masks,
    by_kind: Vec<Masks>,
}

impl Interests {
    fn new(rules: &[Active], every_kind: bool) -> Self {
        let mut interests = Self {
            everywhere: Masks::default(),
            by_kind: vec![Masks::default(); Kind::COUNT],
        };
        for (index, active) in rules.iter().enumerate() {
            let bit = 1 << index;
            for (phase, set) in [
                (Phase::Before, active.rule.kinds()),
                (Phase::After, active.rule.kinds_after()),
            ] {
                if every_kind || set.is_all() {
                    *interests.everywhere.at_mut(phase) |= bit;
                    continue;
                }
                for kind in std::iter::once(FILE.index()).chain(set.indexes()) {
                    if let Some(masks) = interests.by_kind.get_mut(kind) {
                        *masks.at_mut(phase) |= bit;
                    }
                }
            }
        }
        interests
    }

    fn of(&self, kind: Kind, phase: Phase) -> Mask {
        let masks = self.by_kind.get(kind.index()).copied();
        self.everywhere.at(phase) | masks.unwrap_or_default().at(phase)
    }
}

#[derive(Default)]
struct Suppressible {
    updates: u64,
    rules: Mask,
}

struct Run<'a> {
    tree: &'a mut Tree,
    rules: Vec<Active>,
    interests: Interests,
    live: Masks,
    waiting: Vec<Node>,
    emitter: &'a mut Emitter,
    suppressions: &'a mut Suppressions,
    suppressible: Suppressible,
    budget: Budget,
    visits: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Before,
    After,
}

impl Run<'_> {
    fn replaced(&self, node: Node) -> bool {
        self.tree.kind(node) != FILE
            && self.tree.next(node).is_none()
            && self.tree.prev(node).is_none()
            && self.tree.parent(node).is_none()
    }

    const fn retire(&mut self, phase: Phase, rule: usize) {
        *self.live.at_mut(phase) &= !(1 << rule);
    }

    fn check(&mut self) -> Result<(), Broken> {
        self.budget
            .check(self.tree.memory() + self.emitter.memory())
            .map_err(Broken::Limit)
    }

    #[inline(never)]
    fn verdict(&mut self, node: Node, index: usize) -> Verdict {
        let updates = self.suppressions.updates();
        if self.suppressible.updates != updates {
            let rules = self.rules.iter().enumerate();
            let named = rules.filter(|(_, active)| {
                !active.ignores_suppressions && self.suppressions.names(active.id)
            });
            self.suppressible = Suppressible {
                updates,
                rules: named.fold(0, |rules, (index, _)| rules | (1 << index)),
            };
        }
        match self.rules.get(index) {
            Some(active) if self.suppressible.rules & (1 << index) != 0 => {
                self.suppressions.verdict(self.tree, node, active.id)
            }
            _ => Verdict::Free,
        }
    }

    fn is_gone(&self, node: Node, attached: u64) -> bool {
        self.tree.version() != attached && self.replaced(node)
    }

    fn stayed_in_time(&self) -> Result<(), Broken> {
        let mut budget = self.budget;
        budget.join(&self.emitter.budget).map_err(Broken::Limit)
    }

    fn visit_node(
        &mut self,
        node: Node,
        attached: u64,
        live: Mask,
        phase: Phase,
    ) -> Result<bool, Broken> {
        let is_large = self.tree.len(node) > LARGE_NODE;
        let mut waiting = live & self.interests.of(self.tree.kind(node), phase);
        while waiting != 0 {
            let index = waiting.trailing_zeros() as usize;
            waiting &= waiting - 1;
            if is_large {
                self.check()?;
            }
            let verdict = if self.suppressions.any(self.tree) {
                self.verdict(node, index)
            } else {
                Verdict::Free
            };
            if verdict == Verdict::Suppressed
                || (verdict == Verdict::Kept && self.emitter.autocorrect)
            {
                continue;
            }
            let Some(active) = self.rules.get_mut(index) else {
                continue;
            };
            self.emitter.rule = active.id;
            self.emitter.kept = verdict == Verdict::Kept;
            let result = match phase {
                Phase::Before => active.rule.before_visit(self.tree, node, self.emitter),
                Phase::After => active.rule.after_visit(self.tree, node, self.emitter),
            };
            self.emitter.kept = false;
            let failed = result.is_err() || self.tree.has_crashed();
            let rule = active.id;
            self.stayed_in_time()?;
            if failed {
                return Err(Broken::Rule {
                    rule,
                    offset: Some(self.tree.start(node)),
                });
            }
            if self.emitter.stopped {
                self.emitter.stopped = false;
                self.retire(Phase::Before, index);
                self.retire(Phase::After, index);
            }
            if self.emitter.idle {
                self.emitter.idle = false;
                self.retire(phase, index);
            }
            if self.is_gone(node, attached) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn visit(&mut self, node: Node) -> Result<bool, Broken> {
        self.tree.refresh_offsets();
        self.visits += 1;
        if self.visits.is_multiple_of(CHECK_EVERY) {
            self.check()?;
        }
        let live = self.live;
        let attached = self.tree.version();
        if !self.visit_node(node, attached, live.before, Phase::Before)? {
            return Ok(false);
        }
        let mut complete = true;
        let listed = self.tree.version();
        let start = self.waiting.len();
        self.waiting.extend(self.tree.children(node));
        for index in start..self.waiting.len() {
            let Some(child) = self.waiting.get(index).copied() else {
                break;
            };
            complete &= !self.is_gone(child, listed) && self.visit(child)?;
        }
        self.waiting.truncate(start);
        if !complete {
            return Ok(false);
        }
        self.visit_node(node, attached, live.after, Phase::After)
    }

    fn execute(&mut self, config: &Config) -> Result<(), Broken> {
        for active in &mut self.rules {
            active.rule.before_first_node(config);
        }
        self.tree.refresh_offsets();
        let root = self.tree.root();
        if self.visit(root)? {
            for index in 0..self.rules.len() {
                self.check()?;
                let Some(active) = self.rules.get_mut(index) else {
                    continue;
                };
                self.emitter.rule = active.id;
                let result = active.rule.after_last_node(self.tree, self.emitter);
                let failed = result.is_err() || self.tree.has_crashed();
                let rule = active.id;
                self.stayed_in_time()?;
                if failed {
                    return Err(Broken::Rule { rule, offset: None });
                }
            }
        }
        Ok(())
    }
}

struct Properties {
    set: String,
    rule: String,
}

static PROPERTIES: LazyLock<Vec<Properties>> = LazyLock::new(|| {
    let ids = rules::all().iter().map(|definition| definition.id);
    ids.map(|id| {
        let (set, name) = id.split_once(':').unwrap_or(("", id));
        Properties {
            set: format!("ktlint_{set}"),
            rule: format!("ktlint_{set}_{name}"),
        }
    })
    .collect()
});

fn enabled(definition: &Definition, properties: &Properties, config: &Config) -> bool {
    if let Some(only) = &config.only
        && !definition.id.starts_with("internal:")
        && !only.iter().any(|rule| rule == definition.id)
    {
        return false;
    }
    match config.rule_execution(&properties.rule) {
        Some(enabled) => enabled || definition.id.starts_with("internal:"),
        None if definition.explicit => false,
        None => {
            config.rule_execution(&properties.set) != Some(false)
                && (!definition.experimental
                    || config.rule_execution("ktlint_experimental") == Some(true))
                && (!definition.official || config.code_style == CodeStyle::KtlintOfficial)
        }
    }
}

struct Session<'a> {
    config: Config,
    groups: Vec<Vec<&'static Definition>>,
    tree: Tree,
    suppressions: Suppressions,
    locator: Locator,
    source: &'a str,
}

impl Failure {
    #[must_use]
    pub const fn is_syntax_error(&self) -> bool {
        self.line > 0 && self.rule.is_none()
    }
}

fn normalize(text: &str) -> Cow<'_, str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains('\r') {
        Cow::Owned(text.replace("\r\n", "\n").replace('\r', "\n"))
    } else {
        Cow::Borrowed(text)
    }
}

fn is_script(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, extension)| !extension.is_empty() && extension != "kt")
}

impl<'a> Session<'a> {
    fn new(source: &'a str, path: &str, config: &Config) -> Result<Self, Failure> {
        let mut budget = config.budget;
        budget.allows_source(source.len()).map_err(limited)?;
        let text = normalize(source);
        let mut tree = parse_within(&text, is_script(path), &mut budget).map_err(|limit| {
            stack::release();
            limited(limit)
        })?;
        let locator = Locator::new(&text);
        let depth = tree.depth();
        if depth > DEEP {
            stack::release();
        }
        if tree.has_errors()
            && let Some(error) = tree
                .descendants(tree.root())
                .find(|node| tree.kind(*node) == ERROR_ELEMENT)
        {
            if tree.error_message(error) == Some(TOO_COMPLEX) {
                stack::release();
                return Err(limited(Limit::Depth));
            }
            let (line, column) = locator.locate(tree.start(error));
            return Err(Failure {
                line,
                column,
                rule: None,
                limit: None,
                message: format!(
                    "Not a valid Kotlin file ({line}:{column} {})",
                    tree.error_message(error).unwrap_or_default().to_lowercase()
                ),
            });
        }
        if depth > MAX_TREE_DEPTH {
            return Err(limited(Limit::Depth));
        }
        tree.refresh_offsets();
        budget.check(tree.memory()).map_err(limited)?;
        let mut config = config.clone();
        path.clone_into(&mut config.file_path);
        let selected: Vec<&'static Definition> = if config.rule_execution("ktlint") == Some(false) {
            Vec::new()
        } else {
            rules::all()
                .iter()
                .zip(PROPERTIES.iter())
                .filter(|(definition, properties)| enabled(definition, properties, &config))
                .map(|(definition, _)| definition)
                .collect()
        };
        if !selected.is_empty()
            && let Some((name, value, wanted)) = config
                .invalid_number(|rule| selected.iter().any(|definition| definition.id == rule))
        {
            return Err(broken(&format!(
                "The {name} in .editorconfig must be a whole number {wanted}, not `{value}`"
            )));
        }
        let max_line_length = "standard:max-line-length";
        let explicit = "ktlint_standard_max-line-length";
        config.set_max_line_length_rule_enabled(if config.has(explicit) {
            config.rule_execution(explicit) == Some(true)
        } else {
            selected
                .iter()
                .any(|definition| definition.id == max_line_length)
        });
        let (mut internal, mut main, mut last) = (Vec::new(), Vec::new(), Vec::new());
        for definition in selected {
            let group = match definition.id {
                "standard:indent" | "standard:string-template-indent" => &mut last,
                id if id.starts_with("internal:") => &mut internal,
                _ => &mut main,
            };
            group.push(definition);
        }
        let mut groups = vec![internal, main, last];
        for group in &mut groups {
            group.sort_by_key(|definition| definition.id);
        }
        groups.retain(|group| !group.is_empty());
        let suppressions = Suppressions::new(&config);
        Ok(Self {
            config,
            groups,
            tree,
            suppressions,
            locator,
            source,
        })
    }

    fn run(&mut self, emitter: &mut Emitter) -> Result<(), Failure> {
        for group in &self.groups {
            let rules: Vec<Active> = group
                .iter()
                .map(|definition| Active {
                    id: definition.id,
                    ignores_suppressions: definition.ignores_suppressions,
                    rule: (definition.make)(),
                })
                .collect();
            let interests = Interests::new(&rules, self.config.every_kind);
            emitter.budget = self.config.budget;
            let mut run = Run {
                tree: &mut self.tree,
                rules,
                interests,
                live: Masks {
                    before: Mask::MAX,
                    after: Mask::MAX,
                },
                waiting: Vec::new(),
                emitter,
                suppressions: &mut self.suppressions,
                suppressible: Suppressible::default(),
                budget: self.config.budget,
                visits: 0,
            };
            let Err(broken) = run.execute(&self.config) else {
                continue;
            };
            let (rule, offset) = match broken {
                Broken::Rule { rule, offset } => (rule, offset),
                Broken::Limit(limit) => return Err(limited(limit)),
            };
            let (line, column) = match offset {
                Some(offset) if !emitter.autocorrect => self.locator.locate(offset),
                _ => (0, 0),
            };
            return Err(Failure {
                line,
                column,
                rule: Some(rule),
                limit: None,
                message: format!("Internal Error (rule '{rule}') at position '{line}:{column}'"),
            });
        }
        Ok(())
    }

    fn text(&self) -> String {
        self.tree.text(self.tree.root()).into_owned()
    }

    fn check(&self) -> Result<(), Failure> {
        let mut budget = self.config.budget;
        budget.check(self.tree.memory()).map_err(limited)
    }

    fn crlf(&self) -> bool {
        match self.config.end_of_line() {
            EndOfLine::Crlf => true,
            EndOfLine::Lf => false,
            EndOfLine::Cr => self.source.contains('\r'),
        }
    }
}

#[must_use]
pub fn lint_once(source: &str, path: &str, config: &Config) -> (Vec<Finding>, Option<Failure>) {
    lint_into(Emitter::default(), source, path, config)
}

fn lint_into(
    mut emitter: Emitter,
    source: &str,
    path: &str,
    config: &Config,
) -> (Vec<Finding>, Option<Failure>) {
    let mut session = match Session::new(source, path, config) {
        Ok(session) => session,
        Err(failure) => return (Vec::new(), Some(failure)),
    };
    let failure = session.run(&mut emitter).err();
    let findings = emitter
        .raw
        .into_iter()
        .map(|raw| {
            let (line, column) = session.locator.locate(raw.offset);
            Finding {
                line,
                column,
                rule: raw.rule,
                message: raw.message,
                fixable: raw.fixable,
            }
        })
        .collect();
    (findings, failure)
}

struct AccessorSemicolon {
    node: Node,
    split: bool,
}

fn semicolon_before(tree: &Tree, accessor: Node) -> Option<AccessorSemicolon> {
    let mut split = false;
    let mut before = tree.prev(accessor)?;
    while tree.is_white_space(before) || COMMENTS.contains(tree.kind(before)) {
        split |= tree.has_line_break(before);
        before = tree.prev(before)?;
    }
    if tree.kind(before) == PROPERTY_ACCESSOR {
        before = tree.last(before)?;
    }
    (tree.kind(before) == SEMICOLON).then_some(AccessorSemicolon {
        node: before,
        split,
    })
}

fn accessor_semicolons(tree: &Tree, split: bool) -> Vec<Node> {
    tree.descendants(tree.root())
        .filter(|node| tree.kind(*node) == PROPERTY_ACCESSOR)
        .filter_map(|accessor| semicolon_before(tree, accessor))
        .filter(|semicolon| semicolon.split == split)
        .map(|semicolon| semicolon.node)
        .collect()
}

fn drop_split_semicolons(tree: &mut Tree, joined: &[Node]) {
    let mut split = accessor_semicolons(tree, true);
    let joined: HashSet<Node> = joined.iter().copied().collect();
    split.retain(|semicolon| joined.contains(semicolon));
    for semicolon in split {
        if let Some(space) = tree
            .prev(semicolon)
            .filter(|node| tree.is_white_space(*node))
        {
            tree.remove(space);
        }
        tree.remove(semicolon);
    }
}

pub fn format_once(source: &str, path: &str, config: &Config) -> Result<String, Failure> {
    format_and_note(source, path, config, &mut Fixing::new())
}

fn format_and_note(
    source: &str,
    path: &str,
    config: &Config,
    fixing: &mut Fixing,
) -> Result<String, Failure> {
    #[cfg(test)]
    tests::RUNS.with(|runs| runs.set(runs.get() + 1));
    let mut session = Session::new(source, path, config)?;
    let joined = accessor_semicolons(&session.tree, false);
    let mut text = session.text();
    let mut mutated = false;
    for _ in 0..MAX_FORMAT_RUNS {
        let mut emitter = Emitter {
            autocorrect: true,
            ..Emitter::default()
        };
        let done = session.run(&mut emitter);
        fixing.append(&mut emitter.fixing);
        done?;
        if !emitter.fixed {
            break;
        }
        session.check()?;
        let updated = session.text();
        if updated == text {
            break;
        }
        text = updated;
        mutated = true;
    }
    if !mutated {
        return Ok(source.to_owned());
    }
    drop_split_semicolons(&mut session.tree, &joined);
    session.check()?;
    text = session.text();
    if session.tree.has_crashed() {
        return Err(broken("Internal Error while writing the formatted file"));
    }
    if session.crlf() {
        text = text.replace('\n', "\r\n");
    }
    if source.starts_with('\u{feff}') {
        text.insert(0, '\u{feff}');
    }
    Ok(text)
}

fn broken(message: &str) -> Failure {
    Failure {
        line: 0,
        column: 0,
        rule: None,
        limit: None,
        message: message.to_owned(),
    }
}

fn limited(limit: Limit) -> Failure {
    Failure {
        limit: Some(limit),
        ..broken(match limit {
            Limit::Time => "The ktlint rules took longer than the time limit",
            Limit::Memory => "The ktlint rules needed more than the memory limit",
            Limit::Depth => "The code is nested too deeply for the ktlint rules",
        })
    }
}

fn settle(
    source: &str,
    path: &str,
    config: &Config,
    fixing: &mut Fixing,
) -> Result<String, Failure> {
    let mut seen = vec![source.to_owned()];
    let mut text = format_and_note(source, path, config, fixing)?;
    loop {
        if let Some(first) = seen.iter().position(|earlier| *earlier == text) {
            return Ok(seen.swap_remove(first));
        }
        if seen.len() > MAX_SETTLE_RUNS {
            return Err(broken("Formatting does not settle on one result"));
        }
        let next = format_and_note(&text, path, config, fixing).map_err(|failure| {
            if failure.limit.is_some() {
                return failure;
            }
            broken(if failure.line > 0 {
                INVALID
            } else {
                UNREADABLE
            })
        })?;
        seen.push(text);
        text = next;
    }
}

fn on_own_lines(source: &str, comments: &BTreeSet<usize>) -> String {
    let line_end = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut text = String::with_capacity(source.len() + comments.len() * 16);
    let mut indent = String::new();
    let mut is_indent = true;
    let mut at = 0;
    let mut characters = source.chars().peekable();
    while let Some(character) = characters.next() {
        let is_counted = match character {
            '\u{feff}' => !text.is_empty(),
            '\r' => characters.peek() != Some(&'\n'),
            _ => true,
        };
        if is_counted && comments.contains(&at) {
            text.push_str(line_end);
            text.push_str(if indent.is_empty() { "    " } else { &indent });
        }
        if matches!(character, '\n' | '\r') {
            indent.clear();
            is_indent = true;
        } else if is_indent && matches!(character, ' ' | '\t') {
            indent.push(character);
        } else if character != '\u{feff}' {
            is_indent = false;
        }
        text.push(character);
        if is_counted {
            at += character.len_utf16();
        }
    }
    text
}

fn format_stable(
    source: &str,
    path: &str,
    config: &Config,
    fixing: &mut Fixing,
) -> Result<String, Failure> {
    let mut settled = settle(source, path, config, fixing)?;
    let mut parted = BTreeSet::new();
    loop {
        if settled == source {
            return Ok(settled);
        }
        let Some(change) = changes(source, &settled, path, config.budget).map_err(limited)? else {
            return Ok(settled);
        };
        let known = parted.len();
        parted.extend(change.parted);
        if parted.len() == known {
            return Err(would(change.what));
        }
        settled = settle(&on_own_lines(source, &parted), path, config, fixing)?;
    }
}

fn changes(
    source: &str,
    settled: &str,
    path: &str,
    mut budget: Budget,
) -> Result<Option<Change>, Limit> {
    let script = is_script(path);
    let mut before = parse_within(&normalize(source), script, &mut budget)?;
    before.refresh_offsets();
    let mut second = budget.holding(before.memory());
    let mut after = parse_within(&normalize(settled), script, &mut second)?;
    after.refresh_offsets();
    difference(&before, &after, &mut budget)
}

fn keeps_bars(before: &str, after: &str) -> bool {
    before.matches('|').count() == after.matches('|').count()
}

struct Safe {
    text: String,
    is_whole: bool,
}

impl Safe {
    const fn whole(text: String) -> Self {
        Self {
            text,
            is_whole: true,
        }
    }

    const fn part(text: String) -> Self {
        Self {
            text,
            is_whole: false,
        }
    }
}

fn format_with_bars(
    source: &str,
    path: &str,
    config: &Config,
    fixing: &mut Fixing,
) -> Result<Safe, Failure> {
    let formatted = format_stable(source, path, config, fixing);
    let is_kept = match &formatted {
        Ok(text) => keeps_bars(source, text),
        Err(failure) => {
            is_final(failure)
                || !source.contains('|')
                || !fixing
                    .iter()
                    .any(|rule| property(rule) == WHEN_ENTRY_BRACING)
        }
    };
    if is_kept {
        return formatted.map(Safe::whole);
    }
    let unbraced = config.without_rule(WHEN_ENTRY_BRACING);
    let unbraced = format_stable(source, path, &unbraced, fixing);
    let Some(unbraced) = unless_limited(unbraced)?.filter(|text| keeps_bars(source, text)) else {
        return Err(formatted.err().unwrap_or_else(|| broken(CHANGED)));
    };
    let braced = unless_limited(format_stable(&unbraced, path, config, fixing))?;
    let braced = braced.filter(|braced| keeps_bars(source, braced));
    Ok(Safe::part(braced.unwrap_or(unbraced)))
}

const fn is_final(failure: &Failure) -> bool {
    failure.limit.is_some() || failure.line > 0 || failure.rule.is_some()
}

fn unless_limited<T>(result: Result<T, Failure>) -> Result<Option<T>, Failure> {
    match result {
        Ok(text) => Ok(Some(text)),
        Err(failure) if failure.limit.is_some() => Err(failure),
        Err(_) => Ok(None),
    }
}

fn property(rule: &str) -> String {
    format!("ktlint_{}", rule.replace(':', "_"))
}

fn without_crashed(config: &Config, rule: &str) -> Config {
    config.without_rule(&property(rule))
}

fn format_without_culprits(
    source: &str,
    path: &str,
    config: &Config,
    suspects: &[&str],
) -> Result<Option<String>, Failure> {
    let format_without = |off: &[&str]| {
        let config = off
            .iter()
            .fold(config.clone(), |config, rule| config.without_rule(rule));
        let formatted = format_with_bars(source, path, &config, &mut Fixing::new());
        unless_limited(formatted.map(|formatted| formatted.text))
    };
    let mut off = suspects.to_vec();
    let Some(mut best) = format_without(&off)? else {
        return Ok(None);
    };
    let (first, second) = suspects.split_at(suspects.len() >> 1);
    let mut groups = vec![second, first];
    while let Some(group) = groups.pop() {
        let mut fewer = off.clone();
        fewer.retain(|rule| !group.contains(rule));
        if !fewer.is_empty()
            && let Some(text) = format_without(&fewer)?
        {
            best = text;
            off = fewer;
        } else if group.len() > 1 {
            let (first, second) = group.split_at(group.len() >> 1);
            groups.extend([second, first]);
        }
    }
    Ok(Some(best))
}

fn format_safely(source: &str, path: &str, config: &Config) -> Result<Safe, Failure> {
    let mut fixing = Fixing::new();
    let failure = match format_with_bars(source, path, config, &mut fixing) {
        Err(failure) if !is_final(&failure) => failure,
        formatted => return formatted,
    };
    let fixing: BTreeSet<String> = fixing.into_iter().map(property).collect();
    let mut suspects = RISKY.to_vec();
    suspects.retain(|rule| fixing.contains(*rule));
    for suspects in [&suspects, RISKY] {
        if !suspects.is_empty()
            && let Some(text) = format_without_culprits(source, path, config, suspects)?
        {
            return Ok(Safe::part(text));
        }
    }
    Err(failure)
}

fn format_until_stable(source: &str, path: &str, config: &Config) -> Result<String, Failure> {
    let first = format_safely(source, path, config)?;
    if first.is_whole {
        return Ok(first.text);
    }
    let mut text = first.text;
    for _ in 0..MOST_ROUNDS {
        let next = format_safely(&text, path, config)?.text;
        if next == text {
            return unless_changed(source, text, path, config);
        }
        text = next;
    }
    Err(broken(
        "The ktlint rules change this file again on every run",
    ))
}

fn unless_changed(
    source: &str,
    text: String,
    path: &str,
    config: &Config,
) -> Result<String, Failure> {
    match changes(source, &text, path, config.budget).map_err(limited)? {
        Some(change) => Err(would(change.what)),
        None => Ok(text),
    }
}

fn would(what: &str) -> Failure {
    broken(&format!("The ktlint rules would {what}"))
}

pub fn format(source: &str, path: &str, config: &Config) -> Result<String, Failure> {
    let has_comment = |text: &str| {
        COMMENT_BEFORE_HANDLER
            .as_ref()
            .is_none_or(|pattern| pattern.is_match(text))
    };
    let mut config = config.clone();
    config.careful = true;
    let (source, path) = (source.to_owned(), path.to_owned());
    stack::run(move || {
        config.budget = Budget::new(config.limits);
        if !has_comment(&source) {
            return format_until_stable(&source, &path, &config);
        }
        let text = format_until_stable(&source, &path, &config.without_rule(TRY_SPACING))?;
        if has_comment(&text) {
            return Ok(text);
        }
        let text = format_until_stable(&text, &path, &config)?;
        unless_changed(&source, text, &path, &config)
    })
    .unwrap_or_else(|error| Err(broken(&error.to_string())))
}

fn lint_safely(source: &str, path: &str, mut config: Config) -> (Vec<Finding>, Option<Failure>) {
    let mut crash = None;
    for _ in 0..=MOST_CRASHED_RULES {
        let emitter = Emitter {
            seen: Some(HashSet::new()),
            ..Emitter::default()
        };
        let (findings, failure) = lint_into(emitter, source, path, &config);
        let Some(rule) = failure.as_ref().and_then(|failure| failure.rule) else {
            return (findings, failure.or(crash));
        };
        config = without_crashed(&config, rule);
        crash = match (crash, failure) {
            (Some(first), Some(next)) => Some(Failure {
                message: format!("{}, {}", first.message, next.message),
                ..first
            }),
            (first, next) => first.or(next),
        };
    }
    (Vec::new(), crash)
}

#[must_use]
pub fn lint(source: &str, path: &str, config: &Config) -> (Vec<Finding>, Option<Failure>) {
    let mut config = config.clone();
    config.careful = true;
    let (source, path) = (source.to_owned(), path.to_owned());
    stack::run(move || {
        config.budget = Budget::new(config.limits);
        lint_safely(&source, &path, config)
    })
    .unwrap_or_else(|error| (Vec::new(), Some(broken(&error.to_string()))))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::time::Duration;

    use super::*;
    use crate::budget::Limits;

    thread_local! {
        pub static RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    #[test]
    fn a_rule_that_breaks_a_file_is_found_in_few_runs() {
        let source = "class A(val e:Int) {\n    val a = - -e\n    val  b = when (e) {\n        1 -> 2\n        else -> { 3 }\n    } || d\n}\n";
        let mut config = Config::from_properties(HashMap::new());
        config.careful = true;
        RUNS.with(|runs| runs.set(0));
        let text = format_until_stable(source, "A.kt", &config).unwrap();
        assert!(text.contains("= - -e") && text.contains("1 -> {"), "{text}");
        let runs = RUNS.with(std::cell::Cell::get);
        assert!((8..=30).contains(&runs), "{runs}");
    }

    #[test]
    fn a_suppression_is_looked_up_for_the_rules_it_names_only() {
        let lookups = |name: &str| {
            let source = format!(
                "@file:Suppress(\"{name}\")\n\nvar A_b = 1\n{}",
                "fun f() = 1 + 2\n".repeat(20)
            );
            crate::suppression::LOOKUPS.with(|lookups| lookups.set(0));
            let config = Config::from_properties(HashMap::new());
            let (findings, _) = lint_once(&source, "A.kt", &config);
            let is_named = |finding: &Finding| finding.rule == "standard:property-naming";
            assert_eq!(findings.iter().any(is_named), name != "PropertyName");
            crate::suppression::LOOKUPS.with(std::cell::Cell::get)
        };
        let (every, one, none) = (
            lookups("UnusedImport"),
            lookups("PropertyName"),
            lookups("a"),
        );
        assert_eq!((every, none), (0, 0), "{one}");
        assert!(one > 0);
    }

    #[test]
    fn a_limit_holds_after_the_last_rule() {
        let source = "val a = 1\n".repeat(200);
        let budget = |time, memory| Budget::new(Limits { time, memory });
        let compare = |budget| changes(&source, &source, "A.kt", budget);
        let bytes = parse_within(&source, false, &mut Budget::default())
            .unwrap()
            .memory();
        assert_eq!(compare(budget(None, None)), Ok(None));
        assert_eq!(
            compare(budget(Some(Duration::ZERO), None)),
            Err(Limit::Time)
        );
        assert_eq!(
            compare(budget(None, Some(bytes + bytes.div_ceil(2)))),
            Err(Limit::Memory)
        );
    }

    fn compare_with_every_kind(source: &str, style: &str) {
        let mut config = Config::from_properties(
            [
                ("ktlint_code_style", style),
                ("ktlint_experimental", "enabled"),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .into(),
        );
        let run = |config: &Config| {
            (
                lint_once(source, "A.kt", config),
                format_once(source, "A.kt", config),
                lint(source, "A.kt", config),
                format(source, "A.kt", config),
            )
        };
        let with_kinds = run(&config);
        config.every_kind = true;
        assert_eq!(with_kinds, run(&config), "{source}");
    }

    #[test]
    fn the_kinds_of_a_rule_are_all_it_looks_at() {
        let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/kotlin");
        let texts: Vec<String> = std::fs::read_dir(fixtures)
            .unwrap()
            .map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap())
            .collect();
        let mut samples = Vec::new();
        for text in &texts {
            let mut rest = text.as_str();
            while let Some((header, text)) = rest
                .strip_prefix("== ")
                .and_then(|rest| rest.split_once('\n'))
            {
                let length = header.split_once(' ').unwrap().0.parse().unwrap();
                let (source, after) = text.split_at(length);
                rest = after.strip_prefix('\n').unwrap();
                samples.push(source);
            }
        }
        assert!(samples.len() > 100, "{}", samples.len());
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        std::thread::scope(|scope| {
            for part in samples.chunks(samples.len().div_ceil(threads)) {
                _ = scope.spawn(move || {
                    let styles = ["ktlint_official", "android_studio"];
                    for (source, style) in part.iter().zip(styles.into_iter().cycle()) {
                        compare_with_every_kind(source, style);
                    }
                });
            }
        });
    }
}
