use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::budget::{Budget, Limit};
use crate::config::{CodeStyle, Config, EndOfLine};
use crate::ext::Flow;
use crate::kind::{COMMENTS, ERROR_ELEMENT, FILE, Kind, KindSet, PROPERTY_ACCESSOR, SEMICOLON};
use crate::meaning::difference;
use crate::parser::{TOO_COMPLEX, parse};
use crate::rules::{self, Definition};
use crate::suppression::Suppressions;
use crate::tree::{Node, Tree, utf16_len};

const MAX_FORMAT_RUNS: usize = 3;
const MAX_SETTLE_RUNS: usize = 10;
const MAX_TREE_DEPTH: usize = 20_000;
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
    WHEN_ENTRY_BRACING,
];
const WHEN_ENTRY_BRACING: &str = "ktlint_standard_when-entry-bracing";
const TRY_SPACING: &str = "ktlint_standard_try-catch-finally-spacing";
const INVALID: &str = "The ktlint rules would turn this file into code that is not valid Kotlin";
const UNREADABLE: &str = "The ktlint rules would give code they cannot format again";
const CHANGED: &str = "The ktlint rules would change what the code in this file does";

static COMMENT_BEFORE_HANDLER: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "the pattern is a constant")]
    Regex::new(r"(?://[^\n]*\n|\*/)\s*(?:catch|finally)\b").expect("the pattern compiles")
});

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
        self.push(offset, message.into(), true);
        self.fixed |= self.autocorrect;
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

struct Interests {
    everywhere: [Mask; 2],
    by_kind: Vec<[Mask; 2]>,
}

impl Interests {
    fn new(rules: &[Active], every_kind: bool) -> Self {
        let mut interests = Self {
            everywhere: [0; 2],
            by_kind: vec![[0; 2]; Kind::COUNT],
        };
        for (index, active) in rules.iter().enumerate() {
            let bit = 1 << index;
            let sets = [active.rule.kinds(), active.rule.kinds_after()];
            for (phase, set) in sets.into_iter().enumerate() {
                if every_kind || set.is_all() {
                    interests.everywhere[phase] |= bit;
                    continue;
                }
                interests.by_kind[FILE.index()][phase] |= bit;
                for kind in set.indexes() {
                    interests.by_kind[kind][phase] |= bit;
                }
            }
        }
        interests
    }

    fn of(&self, kind: Kind, phase: Phase) -> Mask {
        self.everywhere[phase as usize] | self.by_kind[kind.index()][phase as usize]
    }
}

struct Run<'a> {
    tree: &'a mut Tree,
    rules: Vec<Active>,
    interests: Interests,
    live: [Mask; 2],
    waiting: Vec<Node>,
    emitter: &'a mut Emitter,
    suppressions: &'a mut Suppressions,
    budget: Budget,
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
        self.live[phase as usize] &= !(1 << rule);
    }

    fn visit_node(&mut self, node: Node, live: Mask, phase: Phase) -> Result<bool, Broken> {
        let mut waiting = live & self.interests.of(self.tree.kind(node), phase);
        while waiting != 0 {
            let index = waiting.trailing_zeros() as usize;
            waiting &= waiting - 1;
            let active = &mut self.rules[index];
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
        self.budget
            .spend(self.tree, self.emitter.memory())
            .map_err(Broken::Limit)?;
        let [before, after] = self.live;
        if !self.visit_node(node, before, Phase::Before)? {
            return Ok(false);
        }
        let mut complete = true;
        let start = self.waiting.len();
        self.waiting.extend(self.tree.children(node));
        for index in start..self.waiting.len() {
            let child = self.waiting[index];
            complete &= !self.replaced(child) && self.visit(child)?;
        }
        self.waiting.truncate(start);
        if !complete {
            return Ok(false);
        }
        self.visit_node(node, after, Phase::After)
    }

    fn execute(&mut self, config: &Config) -> Result<(), Broken> {
        for active in &mut self.rules {
            active.rule.before_first_node(config);
        }
        self.tree.refresh_offsets();
        let root = self.tree.root();
        if self.visit(root)? {
            for active in &mut self.rules {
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
        config.budget.allows_source(source.len()).map_err(limited)?;
        let text = normalize(source);
        let mut tree = parse(&text, is_script(path));
        let locator = Locator::new(&text);
        if tree.has_errors()
            && let Some(error) = tree
                .descendants(tree.root())
                .find(|node| tree.kind(*node) == ERROR_ELEMENT)
        {
            if tree.error_message(error) == Some(TOO_COMPLEX) {
                return Err(broken(TOO_COMPLEX));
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
            return Err(broken("The code is nested too deeply to format"));
        }
        tree.refresh_offsets();
        config.budget.check(&tree, 0).map_err(limited)?;
        let mut config = config.clone();
        config.file_path = path.to_owned();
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
            && let Some((name, value)) = config
                .invalid_number(|rule| selected.iter().any(|definition| definition.id == rule))
        {
            return Err(broken(&format!(
                "The {name} in .editorconfig must be a whole number above 0, not `{value}`"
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
        let mut groups = vec![Vec::new(), Vec::new(), Vec::new()];
        for definition in selected {
            let group = match definition.id {
                "standard:indent" | "standard:string-template-indent" => 2,
                id if id.starts_with("internal:") => 0,
                _ => 1,
            };
            groups[group].push(definition);
        }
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
            let mut run = Run {
                tree: &mut self.tree,
                rules,
                interests,
                live: [Mask::MAX; 2],
                waiting: Vec::new(),
                emitter,
                suppressions: &mut self.suppressions,
                budget: self.config.budget,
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
        })
    }
}

fn format_stable(source: &str, path: &str, config: &Config) -> Result<String, Failure> {
    let mut seen = vec![source.to_owned()];
    let mut text = format_once(source, path, config)?;
    let settled = loop {
        if let Some(first) = seen.iter().position(|earlier| *earlier == text) {
            break seen.swap_remove(first);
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
    };
    if settled == source {
        return Ok(settled);
    }
    let script = is_script(path);
    let before = parse(&normalize(source), script);
    config.budget.check(&before, 0).map_err(limited)?;
    let after = parse(&normalize(&settled), script);
    config
        .budget
        .check(&after, before.memory())
        .map_err(limited)?;
    let difference = difference(&before, &after);
    config
        .budget
        .check(&after, before.memory())
        .map_err(limited)?;
    match difference {
        None => Ok(settled),
        Some(what) => Err(broken(&format!("The ktlint rules would {what}"))),
    }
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
            .map_err(|_| broken("The formatter stopped unexpectedly"))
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
    let (first, second) = RISKY.split_at(RISKY.len() / 2);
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
            let (first, second) = group.split_at(group.len() / 2);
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
    let mut config = if COMMENT_BEFORE_HANDLER.is_match(source) {
        config.without_rule(TRY_SPACING)
    } else {
        config.clone()
    };
    config.budget = Budget::new(config.limits);
    config.careful = true;
    with_stack(|| format_until_stable(source, path, &config))?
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
    with_stack(|| lint_safely(source, path, config))
        .unwrap_or_else(|failure| (Vec::new(), Some(failure)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crash_becomes_a_failure_of_one_file() {
        let result: Result<(), Failure> = with_stack(|| std::panic::resume_unwind(Box::new("a")));
        assert_eq!(
            result.unwrap_err().message,
            "The formatter stopped unexpectedly"
        );
        assert_eq!(with_stack(|| 1).unwrap(), 1);
    }

    #[test]
    fn the_kinds_of_a_rule_are_all_it_looks_at() {
        let fixtures = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/kotlin");
        let mut samples = 0;
        for entry in std::fs::read_dir(fixtures).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            let mut rest = text.as_str();
            while let Some((header, text)) = rest
                .strip_prefix("== ")
                .and_then(|rest| rest.split_once('\n'))
            {
                let length = header.split_once(' ').unwrap().0.parse().unwrap();
                let (source, after) = text.split_at(length);
                rest = &after[1..];
                let styles = ["ktlint_official", "android_studio"];
                let mut config = Config::from_properties(
                    [
                        ("ktlint_code_style", styles[samples % 2]),
                        ("ktlint_experimental", "enabled"),
                    ]
                    .map(|(name, value)| (name.to_owned(), value.to_owned()))
                    .into(),
                );
                let run = |config: &Config| {
                    (
                        lint_once(source, "A.kt", config),
                        format_once(source, "A.kt", config),
                    )
                };
                let with_kinds = run(&config);
                config.every_kind = true;
                assert_eq!(with_kinds, run(&config), "{source}");
                samples += 1;
            }
        }
        assert!(samples > 100, "{samples}");
    }
}
