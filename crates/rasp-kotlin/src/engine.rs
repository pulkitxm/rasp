use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::rc::Rc;
use std::sync::LazyLock;

use regex::Regex;

use crate::budget::{Budget, Limit};
use crate::config::{CodeStyle, Config, EndOfLine};
use crate::ext::Flow;
use crate::kind::{COMMENTS, ERROR_ELEMENT, FILE, PROPERTY_ACCESSOR, SEMICOLON};
use crate::meaning::{Change, difference};
use crate::parser::{TOO_COMPLEX, parse_within};
use crate::rules::{self, Definition};
use crate::suppression::Suppressions;
use crate::tree::{Node, Tree, utf16_len};

const MAX_FORMAT_RUNS: usize = 3;
const MAX_SETTLE_RUNS: usize = 10;
const MAX_TREE_DEPTH: usize = 20_000;
const LARGE_NODE: usize = 32 << 10;
const CHECK_EVERY: usize = 16;
const STACK_SIZE: usize = 256 << 20;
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

#[derive(Debug, Default)]
pub struct Emitter {
    autocorrect: bool,
    rule: &'static str,
    fixed: bool,
    stopped: bool,
    idle: bool,
    held: bool,
    raw: Vec<Raw>,
    seen: Option<HashSet<(usize, &'static str, Cow<'static, str>)>>,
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
        self.push(offset, message.into(), !self.held);
        let fix = self.autocorrect && !self.held;
        self.fixed |= fix;
        fix
    }

    pub const fn hold(&mut self, held: bool) {
        self.held = held;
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

struct Run<'a> {
    tree: &'a mut Tree,
    rules: Vec<Active>,
    live: [Rc<[usize]>; 2],
    emitter: &'a mut Emitter,
    suppressions: &'a mut Suppressions,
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

    fn retire(&mut self, phase: Phase, rule: usize) {
        let [before, after] = &mut self.live;
        let live = match phase {
            Phase::Before => before,
            Phase::After => after,
        };
        *live = live
            .iter()
            .copied()
            .filter(|index| *index != rule)
            .collect();
    }

    fn check(&mut self) -> Result<(), Broken> {
        self.budget
            .check(self.tree.memory() + self.emitter.memory())
            .map_err(Broken::Limit)
    }

    fn visit_node(&mut self, node: Node, live: &[usize], phase: Phase) -> Result<bool, Broken> {
        let is_large = self.tree.len(node) > LARGE_NODE;
        for index in live.iter().copied() {
            if is_large {
                self.check()?;
            }
            let Some(active) = self.rules.get_mut(index) else {
                continue;
            };
            if self.suppressions.any(self.tree)
                && !active.ignores_suppressions
                && self.suppressions.suppress(self.tree, node, active.id)
            {
                continue;
            }
            self.emitter.rule = active.id;
            let result = match phase {
                Phase::Before => active.rule.before_visit(self.tree, node, self.emitter),
                Phase::After => active.rule.after_visit(self.tree, node, self.emitter),
            };
            if result.is_err() || self.tree.has_crashed() {
                return Err(Broken::Rule {
                    rule: active.id,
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
            if self.replaced(node) {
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
        let [before, after] = self.live.clone();
        if !self.visit_node(node, &before, Phase::Before)? {
            return Ok(false);
        }
        let mut complete = true;
        if self.tree.first(node).is_some() {
            let children: Vec<Node> = self.tree.children(node).collect();
            for child in children {
                complete &= !self.replaced(child) && self.visit(child)?;
            }
        }
        if !complete {
            return Ok(false);
        }
        self.visit_node(node, &after, Phase::After)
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
                if result.is_err() || self.tree.has_crashed() {
                    return Err(Broken::Rule {
                        rule: active.id,
                        offset: None,
                    });
                }
            }
        }
        Ok(())
    }
}

fn enabled(definition: &Definition, config: &Config) -> bool {
    if let Some(only) = &config.only
        && !definition.id.starts_with("internal:")
        && !only.iter().any(|rule| rule == definition.id)
    {
        return false;
    }
    let (set, name) = definition.id.split_once(':').unwrap_or(("", definition.id));
    let set_enabled = config.rule_execution(&format!("ktlint_{set}")) != Some(false);
    match config.rule_execution(&format!("ktlint_{set}_{name}")) {
        Some(enabled) => enabled || set == "internal",
        None if definition.explicit => false,
        None => {
            set_enabled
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
        let mut tree = parse_within(&text, is_script(path), &mut budget).map_err(limited)?;
        let locator = Locator::new(&text);
        if tree.has_errors()
            && let Some(error) = tree
                .descendants(tree.root())
                .find(|node| tree.kind(*node) == ERROR_ELEMENT)
        {
            if tree.error_message(error) == Some(TOO_COMPLEX) {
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
        if tree.deeper_than(MAX_TREE_DEPTH) {
            return Err(limited(Limit::Depth));
        }
        tree.refresh_offsets();
        budget.check(tree.memory()).map_err(limited)?;
        let mut config = config.clone();
        config.file_path = path.to_owned();
        let selected: Vec<&'static Definition> = if config.rule_execution("ktlint") == Some(false) {
            Vec::new()
        } else {
            rules::all()
                .iter()
                .filter(|definition| enabled(definition, &config))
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
            let live: Rc<[usize]> = (0..rules.len()).collect();
            let mut run = Run {
                tree: &mut self.tree,
                rules,
                live: [Rc::clone(&live), live],
                emitter,
                suppressions: &mut self.suppressions,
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
        split |= tree.text_contains(before, '\n');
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
    let mut session = Session::new(source, path, config)?;
    let joined = accessor_semicolons(&session.tree, false);
    let mut text = session.text();
    let mut mutated = false;
    for _ in 0..MAX_FORMAT_RUNS {
        let mut emitter = Emitter {
            autocorrect: true,
            ..Emitter::default()
        };
        session.run(&mut emitter)?;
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

fn settle(source: &str, path: &str, config: &Config) -> Result<String, Failure> {
    let mut seen = vec![source.to_owned()];
    let mut text = format_once(source, path, config)?;
    loop {
        if let Some(first) = seen.iter().position(|earlier| *earlier == text) {
            return Ok(seen.swap_remove(first));
        }
        if seen.len() > MAX_SETTLE_RUNS {
            return Err(broken("Formatting does not settle on one result"));
        }
        let next = format_once(&text, path, config).map_err(|failure| {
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
    let line_break = if source.contains("\r\n") {
        "\r\n "
    } else {
        "\n "
    };
    let mut text = String::with_capacity(source.len() + comments.len() * line_break.len());
    let mut at = 0;
    let mut characters = source.chars().peekable();
    while let Some(character) = characters.next() {
        let is_counted = match character {
            '\u{feff}' => !text.is_empty(),
            '\r' => characters.peek() != Some(&'\n'),
            _ => true,
        };
        if is_counted && comments.contains(&at) {
            text.push_str(line_break);
        }
        text.push(character);
        if is_counted {
            at += character.len_utf16();
        }
    }
    text
}

fn format_stable(source: &str, path: &str, config: &Config) -> Result<String, Failure> {
    let mut settled = settle(source, path, config)?;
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
            return Err(broken(&format!("The ktlint rules would {}", change.what)));
        }
        settled = settle(&on_own_lines(source, &parted), path, config)?;
    }
}

fn changes(
    source: &str,
    settled: &str,
    path: &str,
    mut budget: Budget,
) -> Result<Option<Change>, Limit> {
    let script = is_script(path);
    let before = parse_within(&normalize(source), script, &mut budget)?;
    let mut second = budget.holding(before.memory());
    let after = parse_within(&normalize(settled), script, &mut second)?;
    difference(&before, &after, &mut budget)
}

fn keeps_bars(before: &str, after: &str) -> bool {
    before.matches('|').count() == after.matches('|').count()
}

fn format_with_bars(source: &str, path: &str, config: &Config) -> Result<String, Failure> {
    let formatted = format_stable(source, path, config);
    let is_kept = match &formatted {
        Ok(text) => keeps_bars(source, text),
        Err(failure) => is_final(failure) || !source.contains('|'),
    };
    if is_kept {
        return formatted;
    }
    let unbraced = format_stable(source, path, &config.without_rule(WHEN_ENTRY_BRACING));
    let Some(unbraced) = unless_limited(unbraced)?.filter(|text| keeps_bars(source, text)) else {
        return formatted.and(Err(broken(CHANGED)));
    };
    Ok(unless_limited(format_stable(&unbraced, path, config))?
        .filter(|braced| keeps_bars(source, braced))
        .unwrap_or(unbraced))
}

const fn is_final(failure: &Failure) -> bool {
    failure.limit.is_some() || failure.line > 0 || failure.rule.is_some()
}

fn unless_limited(result: Result<String, Failure>) -> Result<Option<String>, Failure> {
    match result {
        Ok(text) => Ok(Some(text)),
        Err(failure) if failure.limit.is_some() => Err(failure),
        Err(_) => Ok(None),
    }
}

fn with_stack<T: Send>(work: impl FnOnce() -> T + Send) -> Result<T, Failure> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(scope, work)
            .map_err(|error| broken(&error.to_string()))?
            .join()
            .map_or_else(|panic| std::panic::resume_unwind(panic), Ok)
    })
}

fn without_crashed(config: &Config, rule: &str) -> Config {
    config.without_rule(&format!("ktlint_{}", rule.replace(':', "_")))
}

fn format_without_culprits(
    source: &str,
    path: &str,
    config: &Config,
) -> Result<Option<String>, Failure> {
    let format_without = |off: &[&str]| {
        let config = off
            .iter()
            .fold(config.clone(), |config, rule| config.without_rule(rule));
        unless_limited(format_with_bars(source, path, &config))
    };
    let mut off = RISKY.to_vec();
    let Some(mut best) = format_without(&off)? else {
        return Ok(None);
    };
    let (first, second) = RISKY.split_at(RISKY.len() >> 1);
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

fn format_safely(source: &str, path: &str, config: &Config) -> Result<String, Failure> {
    let formatted = format_with_bars(source, path, config);
    if formatted.as_ref().err().is_none_or(is_final) {
        return formatted;
    }
    format_without_culprits(source, path, config)?.map_or(formatted, Ok)
}

fn format_until_stable(source: &str, path: &str, config: &Config) -> Result<String, Failure> {
    if let Some(text) = unless_limited(format_stable(source, path, config))?
        && keeps_bars(source, &text)
    {
        return Ok(text);
    }
    let mut text = format_safely(source, path, config)?;
    for _ in 0..MOST_ROUNDS {
        let next = format_safely(&text, path, config)?;
        if next == text {
            return Ok(text);
        }
        text = next;
    }
    Err(broken(
        "The ktlint rules change this file again on every run",
    ))
}

pub fn format(source: &str, path: &str, config: &Config) -> Result<String, Failure> {
    let has_comment = |text: &str| {
        COMMENT_BEFORE_HANDLER
            .as_ref()
            .is_none_or(|pattern| pattern.is_match(text))
    };
    let mut config = config.clone();
    config.budget = Budget::new(config.limits);
    config.careful = true;
    with_stack(|| {
        if !has_comment(source) {
            return format_until_stable(source, path, &config);
        }
        let text = format_until_stable(source, path, &config.without_rule(TRY_SPACING))?;
        if has_comment(&text) {
            return Ok(text);
        }
        format_until_stable(&text, path, &config)
    })?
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

pub fn lint(source: &str, path: &str, config: &Config) -> (Vec<Finding>, Option<Failure>) {
    let mut config = config.clone();
    config.budget = Budget::new(config.limits);
    config.careful = true;
    with_stack(|| lint_safely(source, path, config))
        .unwrap_or_else(|failure| (Vec::new(), Some(failure)))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::budget::Limits;

    fn depth(level: usize) -> usize {
        let frame = std::hint::black_box([level; 1024]);
        if level == 0 {
            return 0;
        }
        depth(level - 1) + usize::from(frame.contains(&level))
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

    #[test]
    #[should_panic(expected = "a crash")]
    fn a_crash_is_not_hidden() {
        let crash = || assert!(std::hint::black_box(false), "a crash");
        assert_eq!(with_stack(crash), Ok(()));
    }

    #[test]
    fn the_formatter_has_a_large_stack() {
        assert_eq!(with_stack(|| depth(8000)), Ok(8000));
    }
}
