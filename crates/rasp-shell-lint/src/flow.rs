use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use rasp_shell::Token;
use rasp_shell::ast::{Command, Word, WordPart};

use crate::commands::Call;
use crate::defined::Defined;
use crate::dialect::Dialect;
use crate::events::{Action, Attributes, Event, Value, effects, scope_kind};
use crate::script::Script;
use crate::tree::{Id, Node, Place, Role};
use crate::words;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Shape(u8);

impl Shape {
    pub const NOTHING: Self = Self(0);
    pub const EMPTY: Self = Self(1);
    pub const NUMBER: Self = Self(2);
    pub const NAME: Self = Self(4);
    pub const ANY: Self = Self(8);

    #[must_use]
    pub const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn may_be(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    #[must_use]
    pub const fn is_one_word(self) -> bool {
        (self.may_be(Self::NUMBER) || self.may_be(Self::NAME)) && !self.may_be(Self::ANY)
    }

    #[must_use]
    pub const fn is_number(self) -> bool {
        self.0 == Self::NUMBER.0
    }

    #[must_use]
    pub fn of_text(text: &str) -> Self {
        if text.is_empty() {
            Self::EMPTY
        } else if text.bytes().all(|byte| byte.is_ascii_digit()) {
            Self::NUMBER
        } else if text.contains([' ', '\t', '\n', '*', '?', '[']) {
            Self::ANY
        } else {
            Self::NAME
        }
    }

    const fn then(self, next: Self) -> Self {
        let any = (self.0 | next.0) & Self::ANY.0;
        let empty = self.0 & next.0 & Self::EMPTY.0;
        let filled = Self::NUMBER.or(Self::NAME);
        let mut kinds = 0;
        if self.may_be(Self::EMPTY) {
            kinds |= next.0 & (Self::NUMBER.0 | Self::NAME.0);
        }
        if next.may_be(Self::EMPTY) {
            kinds |= self.0 & (Self::NUMBER.0 | Self::NAME.0);
        }
        if self.may_be(filled) && next.may_be(filled) {
            kinds |= if self.may_be(Self::NAME) || next.may_be(Self::NAME) {
                Self::NAME.0
            } else {
                Self::NUMBER.0
            };
        }
        Self(any | empty | kinds)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each bool is one thing that can be true on some path"
)]
pub struct Facts {
    pub shape: Shape,
    pub assigned: bool,
    pub unassigned: bool,
    pub unset: bool,
    pub integer: bool,
    pub array: bool,
    pub exported: bool,
}

const COUNTED_BY_THE_SHELL: &[&str] = &[
    "BASHPID",
    "BASH_SUBSHELL",
    "COLUMNS",
    "EPOCHREALTIME",
    "EPOCHSECONDS",
    "EUID",
    "HISTFILESIZE",
    "HISTSIZE",
    "LINENO",
    "LINES",
    "OPTIND",
    "PPID",
    "RANDOM",
    "READLINE_POINT",
    "SECONDS",
    "SHLVL",
    "SRANDOM",
    "UID",
    "FLAGS_ERROR",
    "FLAGS_FALSE",
    "FLAGS_TRUE",
];

impl Facts {
    const FRESH: Self = Self {
        shape: Shape::ANY,
        assigned: false,
        unassigned: true,
        unset: false,
        integer: false,
        array: false,
        exported: false,
    };

    const fn or(self, other: Self) -> Self {
        Self {
            shape: self.shape.or(other.shape),
            assigned: self.assigned || other.assigned,
            unassigned: self.unassigned || other.unassigned,
            unset: self.unset || other.unset,
            integer: self.integer || other.integer,
            array: self.array || other.array,
            exported: self.exported || other.exported,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Switches {
    pub errexit: Switch,
    pub nounset: Switch,
    pub pipefail: Switch,
    pub noglob: Switch,
    pub lastpipe: Switch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Switch {
    #[default]
    Off,
    On,
    Either,
}

impl Switch {
    fn or(self, other: Self) -> Self {
        if self == other { self } else { Self::Either }
    }

    #[must_use]
    pub const fn may_be_on(self) -> bool {
        !matches!(self, Self::Off)
    }
}

impl Switches {
    fn or(self, other: Self) -> Self {
        Self {
            errexit: self.errexit.or(other.errexit),
            nounset: self.nounset.or(other.nounset),
            pipefail: self.pipefail.or(other.pipefail),
            noglob: self.noglob.or(other.noglob),
            lastpipe: self.lastpipe.or(other.lastpipe),
        }
    }

    const fn set_letter(&mut self, letter: char, on: Switch) {
        match letter {
            'e' => self.errexit = on,
            'u' => self.nounset = on,
            'f' => self.noglob = on,
            _ => {}
        }
    }

    fn set_name(&mut self, name: &str, on: Switch) {
        match name {
            "errexit" => self.errexit = on,
            "nounset" => self.nounset = on,
            "noglob" => self.noglob = on,
            "pipefail" => self.pipefail = on,
            "lastpipe" => self.lastpipe = on,
            _ => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    variables: Rc<[Facts]>,
    functions: Defined,
    switches: Switches,
}

impl State {
    fn or(mut self, other: &Self) -> Self {
        if !Rc::ptr_eq(&self.variables, &other.variables) && self.variables != other.variables {
            let joined = Rc::make_mut(&mut self.variables);
            for (one, two) in joined.iter_mut().zip(other.variables.iter()) {
                *one = one.or(*two);
            }
        }
        self.functions.join(&other.functions);
        self.switches = self.switches.or(other.switches);
        self
    }
}

fn join(one: Option<State>, two: Option<State>) -> Option<State> {
    match (one, two) {
        (Some(one), Some(two)) => Some(one.or(&two)),
        (one, two) => one.or(two),
    }
}

#[derive(Debug, Default)]
pub struct Flow {
    gave_up: bool,
    reached: Vec<bool>,
    seen: Vec<bool>,
    facts: HashMap<Id, Facts>,
    switches: HashMap<Id, Switches>,
    targets: HashMap<Id, BTreeSet<Id>>,
    names: HashMap<String, u32>,
    at_end: Option<Rc<[Facts]>>,
    defined: BTreeSet<Id>,
    run_by_script: BTreeSet<Id>,
    left_at_end: BTreeSet<Id>,
}

const MOST_STEPS: usize = 400_000;
const MOST_ROUNDS: usize = 40;
const DEEPEST_CALL: usize = 24;
const KEPT_RUNS: usize = 6;
const VARIABLES_A_STEP: usize = 16;
const SEPARATE_RUNS: usize = 4;

impl Flow {
    pub(crate) fn of(script: &Script<'_>) -> Self {
        let most = script.settings.most_steps;
        let exact = Self::within(script, MOST_STEPS.min(most), usize::MAX);
        if exact.gave_up {
            return Self::within(script, most, SEPARATE_RUNS);
        }
        exact
    }

    fn within(script: &Script<'_>, most_steps: usize, separate_runs: usize) -> Self {
        let mut names = HashMap::new();
        for event in &script.events().all {
            let next = number(names.len());
            _ = names.entry(event.name.clone().into_owned()).or_insert(next);
        }
        for name in script.events().functions.keys() {
            let next = number(names.len());
            _ = names.entry((*name).to_owned()).or_insert(next);
        }
        let size = script.tree.all_ids().last().map_or(0, |id| id.index() + 1);
        let mut run = Run {
            script,
            flow: Self {
                reached: vec![false; size],
                seen: vec![false; size],
                names,
                ..Self::default()
            },
            state: None,
            frames: vec![Frame::default()],
            active: Vec::new(),
            known: HashMap::new(),
            entered: HashMap::new(),
            steps: 0,
            most_steps,
            separate_runs,
        };
        run.whole();
        run.flow.gave_up = run.steps >= most_steps;
        run.flow
    }

    #[must_use]
    pub const fn gave_up(&self) -> bool {
        self.gave_up
    }

    #[must_use]
    pub fn is_reached(&self, stmt: Id) -> bool {
        self.reached.get(stmt.index()).copied().unwrap_or(false)
    }

    #[must_use]
    pub fn is_seen(&self, stmt: Id) -> bool {
        self.seen.get(stmt.index()).copied().unwrap_or(false)
    }

    #[must_use]
    pub fn facts(&self, read: Id) -> Option<Facts> {
        self.facts.get(&read).copied()
    }

    #[must_use]
    pub fn switches(&self, stmt: Id) -> Switches {
        self.switches.get(&stmt).copied().unwrap_or_default()
    }

    pub fn functions_run_by(&self, command: Id) -> impl Iterator<Item = Id> {
        self.targets.get(&command).into_iter().flatten().copied()
    }

    #[must_use]
    pub fn is_run(&self, body: Id) -> bool {
        self.targets.values().any(|bodies| bodies.contains(&body))
    }

    #[must_use]
    pub fn is_lost(&self, body: Id) -> bool {
        self.defined.contains(&body)
            && !self.run_by_script.contains(&body)
            && !self.left_at_end.contains(&body)
    }

    #[must_use]
    pub fn at_end(&self, name: &str) -> Option<Facts> {
        let at = *self.names.get(name)?;
        self.at_end.as_ref()?.get(at as usize).copied()
    }
}

fn number(at: usize) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

#[derive(Debug, Default)]
struct Frame {
    returns: Option<State>,
    exits: Option<State>,
    locals: BTreeMap<u32, Facts>,
    loops: Vec<Jumps>,
}

#[derive(Debug, Default)]
struct Jumps {
    breaks: Option<State>,
    continues: Option<State>,
}

#[derive(Debug, Clone, Default)]
struct Ends {
    after: Option<State>,
    exits: Option<State>,
}

type Kept = Vec<(State, Ends)>;

struct Run<'s, 'a> {
    script: &'s Script<'a>,
    flow: Flow,
    state: Option<State>,
    frames: Vec<Frame>,
    active: Vec<Id>,
    known: HashMap<Id, Kept>,
    entered: HashMap<Id, (usize, Option<State>)>,
    steps: usize,
    most_steps: usize,
    separate_runs: usize,
}

impl<'a> Run<'_, 'a> {
    fn whole(&mut self) {
        let mut switches = Switches::default();
        if let Some(line) = self.script.text.strip_prefix("#!") {
            let words = line.lines().next().unwrap_or_default().split_whitespace();
            for word in words.skip(1).filter_map(|word| word.strip_prefix('-')) {
                for letter in word.chars().filter(|_| !word.starts_with('-')) {
                    switches.set_letter(letter, Switch::On);
                }
            }
        }
        self.state = Some(State {
            variables: self.at_start(),
            functions: Defined::default(),
            switches,
        });
        self.children(Id::ROOT);
        let returned = self
            .frames
            .last_mut()
            .and_then(|frame| frame.returns.take());
        self.state = join(self.state.take(), returned);
        if let Some(end) = self.state.take() {
            self.never_called(&end);
        }
        self.flow.run_by_script = self.flow.targets.values().flatten().copied().collect();
    }

    fn never_called(&mut self, end: &State) {
        self.flow.left_at_end.extend(end.functions.ids());
        self.flow.at_end = Some(Rc::clone(&end.variables));
        let never_called: Vec<Id> = end
            .functions
            .ids()
            .filter(|body| !self.flow.is_seen(*body))
            .collect();
        for body in never_called {
            self.state = Some(end.clone());
            self.body(body);
        }
    }

    fn children(&mut self, id: Id) {
        let children: Vec<Id> = self.script.tree.children(id).collect();
        for child in children {
            self.visit(child);
        }
    }

    fn visit(&mut self, id: Id) {
        self.steps += 1;
        if self.steps >= self.most_steps {
            return;
        }
        if scope_kind(&self.script.tree, id).is_some_and(|_| !self.runs_here(id)) {
            let before = self.state.clone();
            self.frames.push(Frame::default());
            self.inside(id);
            drop(self.frames.pop());
            let after = std::mem::replace(&mut self.state, before);
            if self.script.tree.role(id) == Role::BatsBody
                && let (Some(state), Some(after)) = (&mut self.state, after)
            {
                state.functions = after.functions;
            }
        } else {
            self.inside(id);
        }
    }

    fn runs_here(&self, id: Id) -> bool {
        let tree = &self.script.tree;
        let is_last = tree.role(id) == Role::Right
            && !tree
                .parent(id)
                .and_then(|command| tree.parent(command))
                .is_some_and(|stmt| {
                    tree.role(stmt) == Role::Left
                        && tree
                            .parent(stmt)
                            .is_some_and(|parent| self.script.is_pipe(parent))
                });
        let is_background =
            matches!(tree.node(id), Some(Node::Stmt(stmt)) if stmt.background || stmt.coprocess);
        let lastpipe = self
            .state
            .as_ref()
            .is_some_and(|state| state.switches.lastpipe == Switch::On);
        is_last && !is_background && (self.script.dialect == Dialect::Ksh || lastpipe)
    }

    fn inside(&mut self, id: Id) {
        match self.script.tree.node(id) {
            Some(Node::Stmt(_)) => self.stmt(id),
            Some(Node::Command(command)) => self.command(id, command),
            Some(Node::Part(WordPart::Param(_)) | Node::Arithm(_)) => {
                self.read(id);
                self.children(id);
                self.apply(id);
            }
            Some(Node::Assign(_)) => {
                self.children(id);
                if !self.is_prefix(id) {
                    self.apply(id);
                }
            }
            Some(Node::Redirect(_)) => {
                self.children(id);
                self.apply(id);
            }
            _ => self.children(id),
        }
    }

    fn is_prefix(&self, assign: Id) -> bool {
        self.script.tree.role(assign) == Role::Assign
            && self
                .script
                .tree
                .parent(assign)
                .is_some_and(|command| self.script.call(command).is_some())
    }

    fn stmt(&mut self, id: Id) {
        if let Some(seen) = self.flow.seen.get_mut(id.index()) {
            *seen = true;
        }
        if let Some(state) = &self.state {
            if let Some(reached) = self.flow.reached.get_mut(id.index()) {
                *reached = true;
            }
            let now = state.switches;
            _ = self
                .flow
                .switches
                .entry(id)
                .and_modify(|known| *known = known.or(now))
                .or_insert(now);
        }
        if self.script.tree.role(id) == Role::BatsBody {
            self.know_status();
        }
        self.children(id);
    }

    fn know_status(&mut self) {
        let at = self.flow.names.get("status").copied();
        if let (Some(at), Some(state)) = (at, &mut self.state)
            && let Some(facts) = Rc::make_mut(&mut state.variables).get_mut(at as usize)
        {
            facts.shape = Shape::NUMBER;
        }
    }

    fn read(&mut self, id: Id) {
        for effect in effects(self.script, id) {
            if effect.first && effect.event.action.reads() {
                self.remember(id, &effect.event);
            }
        }
    }

    fn remember(&mut self, id: Id, event: &Event<'a>) {
        let Some(facts) = self.current(&event.name) else {
            return;
        };
        _ = self
            .flow
            .facts
            .entry(id)
            .and_modify(|known| *known = known.or(facts))
            .or_insert(facts);
    }

    fn current(&self, name: &str) -> Option<Facts> {
        let at = *self.flow.names.get(name)?;
        self.state.as_ref()?.variables.get(at as usize).copied()
    }

    fn apply(&mut self, id: Id) {
        for effect in effects(self.script, id) {
            if !effect.first || effect.event.action.writes() {
                self.change(&effect.event);
            }
        }
    }

    fn change(&mut self, event: &Event<'a>) {
        let Some(at) = self.flow.names.get(event.name.as_ref()).copied() else {
            return;
        };
        let Some(before) = self.current(&event.name) else {
            return;
        };
        let after = self.changed(before, event);
        if event.attributes.local
            && let Some(frame) = self.frames.last_mut()
        {
            _ = frame.locals.entry(at).or_insert(before);
        }
        if event.attributes.global
            && let Some(outer) = self
                .frames
                .last_mut()
                .and_then(|frame| frame.locals.get_mut(&at))
        {
            *outer = after;
            return;
        }
        if after != before
            && let Some(state) = &mut self.state
            && let Some(facts) = Rc::make_mut(&mut state.variables).get_mut(at as usize)
        {
            *facts = after;
        }
    }

    fn changed(&self, before: Facts, event: &Event<'a>) -> Facts {
        let Attributes {
            local,
            exported,
            integer,
            array,
            table,
            ..
        } = event.attributes;
        let mut facts = Facts {
            integer: before.integer && !local || integer,
            array: before.array && !local || array || table,
            exported: before.exported || exported,
            ..before
        };
        match event.action {
            Action::Write { value, append } => {
                let mut shape = self.shape_of(value);
                if value == Value::Kept {
                    shape = before.shape;
                } else if append {
                    shape = before.shape.then(shape);
                }
                facts.shape = if facts.integer { Shape::NUMBER } else { shape };
                facts.array |= matches!(value, Value::Array(_));
                facts.assigned = true;
                facts.unassigned = false;
                facts.unset = false;
            }
            Action::Element { value } => {
                facts.shape = before.shape.or(self.shape_of(value));
                facts.array = true;
                facts.assigned = true;
                facts.unassigned = false;
                facts.unset = false;
            }
            Action::Declare if local => {
                facts.shape = if integer { Shape::NUMBER } else { Shape::EMPTY };
                facts.assigned = false;
                facts.unassigned = true;
                facts.unset = true;
            }
            Action::Unset => {
                facts = Facts {
                    shape: Shape::EMPTY,
                    unset: true,
                    ..Facts::FRESH
                };
            }
            Action::Declare | Action::Read | Action::ReadLength | Action::ReadIfSet => {}
        }
        facts
    }

    fn at_start(&self) -> Rc<[Facts]> {
        let mut variables = vec![Facts::FRESH; self.flow.names.len()];
        for name in COUNTED_BY_THE_SHELL {
            let at = self
                .flow
                .names
                .get(*name)
                .and_then(|at| usize::try_from(*at).ok());
            if let Some(facts) = at.and_then(|at| variables.get_mut(at)) {
                *facts = Facts {
                    shape: Shape::NUMBER,
                    assigned: true,
                    unassigned: false,
                    ..Facts::FRESH
                };
            }
        }
        variables.into()
    }

    fn shape_of(&self, value: Value) -> Shape {
        match value {
            Value::Unknown | Value::Kept | Value::Array(_) => Shape::ANY,
            Value::Number => Shape::NUMBER,
            Value::Name => Shape::NAME,
            Value::Nothing => Shape::EMPTY,
            Value::Items(id) => self
                .script
                .tree
                .children(id)
                .filter(|id| self.script.tree.role(*id) == Role::ForItem)
                .filter_map(|id| self.script.word_of(id))
                .map(|word| self.shape_of_item(word))
                .reduce(Shape::or)
                .unwrap_or(Shape::ANY),
            Value::Word(id) => self
                .script
                .word_of(id)
                .map_or(Shape::ANY, |word| self.shape_of_word(word)),
        }
    }

    fn shape_of_item(&self, word: &Word) -> Shape {
        let is_one_item = word.parts.iter().all(|part| {
            matches!(
                part,
                WordPart::Lit(_) | WordPart::Single(_) | WordPart::Double(_)
            )
        });
        if is_one_item {
            self.shape_of_word(word)
        } else {
            Shape::ANY
        }
    }

    fn shape_of_word(&self, word: &Word) -> Shape {
        if words::has_braces(word) {
            return Shape::ANY;
        }
        self.shape_of_parts(&word.parts, false)
    }

    fn shape_of_parts(&self, parts: &[WordPart], in_quotes: bool) -> Shape {
        parts.iter().fold(Shape::EMPTY, |shape, part| {
            shape.then(self.shape_of_part(part, in_quotes))
        })
    }

    fn shape_of_part(&self, part: &WordPart, in_quotes: bool) -> Shape {
        match part {
            WordPart::Lit(lit) => Shape::of_text(&words::unescaped(&lit.value, in_quotes)),
            WordPart::Single(quoted) => Shape::of_text(&quoted.value),
            WordPart::Double(quoted) => self.shape_of_parts(&quoted.parts, true),
            WordPart::Arithm(_) => Shape::NUMBER,
            WordPart::Param(param) => {
                let Some(name) = words::param_name(param) else {
                    return Shape::ANY;
                };
                if !param.simple() {
                    return Shape::ANY;
                }
                if matches!(name, "#" | "?" | "$" | "!") {
                    return Shape::NUMBER;
                }
                self.current(name).map_or(Shape::ANY, |facts| facts.shape)
            }
            WordPart::Cmd(_) | WordPart::Proc(_) | WordPart::Glob(_) => Shape::ANY,
        }
    }

    fn command(&mut self, id: Id, command: &'a Command) {
        match command {
            Command::Func(func) => {
                let body = self.script.tree.children(id).next();
                for name in &func.names {
                    self.define(words::name(name), body);
                }
            }
            Command::Binary(binary) => {
                let sides: Vec<Id> = self.script.tree.children(id).collect();
                let [left, right] = sides.as_slice() else {
                    return;
                };
                self.visit(*left);
                let between = self.state.clone();
                self.visit(*right);
                if matches!(binary.op, Token::AndAnd | Token::OrOr) {
                    self.state = join(self.state.take(), between);
                }
            }
            Command::If(_) => self.if_clause(id),
            Command::Case(_) => self.case_clause(id),
            Command::While(_) | Command::For(_) | Command::Repeat(_) => self.loop_clause(id),
            Command::TestDecl(_) => self.children(id),
            _ => {
                if let Some(call) = self.script.call(id) {
                    self.call(id, call);
                } else {
                    self.children(id);
                    self.apply(id);
                }
            }
        }
    }

    fn define(&mut self, name: &str, body: Option<Id>) {
        if let (Some(at), Some(state), Some(body)) = (
            self.flow.names.get(name).copied(),
            self.state.as_mut(),
            body,
        ) {
            _ = self.flow.defined.insert(body);
            state.functions.define(at, body);
        }
    }

    fn stmts(&mut self, id: Id, wanted: &[Place]) {
        let children: Vec<Id> = self.script.tree.children(id).collect();
        for child in children {
            if matches!(self.script.tree.role(child), Role::Stmt(place) if wanted.contains(&place))
            {
                self.visit(child);
            }
        }
    }

    fn if_clause(&mut self, id: Id) {
        self.stmts(id, &[Place::Condition]);
        let tested = self.state.clone();
        self.stmts(id, &[Place::Then, Place::Else]);
        let is_else = self
            .script
            .tree
            .children(id)
            .any(|id| self.script.tree.role(id) == Role::Stmt(Place::Else));
        let after = self.state.take();
        let other = self
            .script
            .tree
            .children(id)
            .find(|id| self.script.tree.role(*id) == Role::Elif);
        if is_else {
            self.state = after;
            return;
        }
        self.state = tested;
        if let Some(other) = other {
            self.if_clause(other);
        }
        self.state = join(after, self.state.take());
    }

    fn case_clause(&mut self, id: Id) {
        let tree = &self.script.tree;
        let children: Vec<Id> = tree.children(id).collect();
        let mut after = None;
        let mut falls = None;
        let mut entry = None;
        let mut takes_all = false;
        for child in children {
            let Some(Node::Item(item)) = self.script.tree.node(child) else {
                self.visit(child);
                entry.clone_from(&self.state);
                continue;
            };
            takes_all |= item
                .patterns
                .iter()
                .any(|pattern| words::is_plain(pattern) && pattern.lit().as_deref() == Some("*"));
            self.state = join(entry.clone(), falls.take());
            self.children(child);
            if matches!(item.op, Token::SemiAnd | Token::DblSemiAnd) {
                falls.clone_from(&self.state);
            }
            if item.op != Token::SemiAnd {
                after = join(after, self.state.take());
            }
        }
        self.state = join(after, falls);
        if !takes_all {
            self.state = join(self.state.take(), entry);
        }
    }

    fn loop_clause(&mut self, id: Id) {
        let tree = &self.script.tree;
        let before: Vec<Id> = tree
            .children(id)
            .filter(|id| !matches!(tree.role(*id), Role::Stmt(_)))
            .collect();
        for child in before {
            self.visit(child);
        }
        let mut entry = self.state.clone();
        let mut end = None;
        for _ in 0..MOST_ROUNDS {
            self.state.clone_from(&entry);
            self.stmts(id, &[Place::LoopCondition]);
            end.clone_from(&self.state);
            self.apply_loop_names(id);
            if let Some(frame) = self.frames.last_mut() {
                frame.loops.push(Jumps::default());
            }
            self.stmts(id, &[Place::LoopBody]);
            let jumps = self
                .frames
                .last_mut()
                .and_then(|frame| frame.loops.pop())
                .unwrap_or_default();
            end = join(end, jumps.breaks);
            let again = join(self.state.take(), jumps.continues);
            let next = join(entry.clone(), again);
            if next == entry || self.steps >= self.most_steps {
                break;
            }
            entry = next;
        }
        self.state = end;
    }

    fn forget_functions(&mut self, call: &Call<'a>) {
        let [option, names @ ..] = call.args() else {
            return;
        };
        if !option.is("-f") {
            return;
        }
        for name in names.iter().filter_map(|name| name.literal.as_deref()) {
            if let (Some(at), Some(state)) = (self.flow.names.get(name), &mut self.state) {
                state.functions.forget(*at);
            }
        }
    }

    fn apply_loop_names(&mut self, id: Id) {
        for effect in effects(self.script, id) {
            self.change(&effect.event);
        }
    }

    fn call(&mut self, id: Id, call: &Call<'a>) {
        self.children(id);
        self.apply(id);
        match call.name.as_ref() {
            "exit" if call.at == 0 => {
                let state = self.state.take();
                if let Some(frame) = self.frames.last_mut() {
                    frame.exits = join(frame.exits.take(), state);
                }
            }
            "return" if call.at == 0 => {
                let state = self.state.take();
                if let Some(frame) = self.frames.last_mut() {
                    frame.returns = join(frame.returns.take(), state);
                }
            }
            "break" | "continue" if call.at == 0 => self.jump(call),
            "set" | "shopt" => self.switch(call),
            "unset" => self.forget_functions(call),
            _ => {}
        }
        if let Some(file) = self.script.sourced_by(call)
            && self.active.len() < DEEPEST_CALL
            && !self.active.contains(&file)
        {
            self.active.push(file);
            self.children(file);
            _ = self.active.pop();
            return;
        }
        let bodies = call
            .first()
            .and_then(|name| self.flow.names.get(name))
            .and_then(|name| self.state.as_ref()?.functions.get(*name).cloned());
        if let Some(bodies) = bodies {
            self.flow
                .targets
                .entry(id)
                .or_default()
                .extend(bodies.ids());
            let entry = self.state.take();
            let mut after = None;
            for body in bodies.ids() {
                self.state.clone_from(&entry);
                self.body(*body);
                after = join(after, self.state.take());
            }
            self.state = after;
            self.keep_locals(entry);
        }
    }

    fn keep_locals(&mut self, entry: Option<State>) {
        if let (Some(state), Some(entry), Some(frame)) =
            (&mut self.state, entry, self.frames.last())
        {
            for name in frame.locals.keys() {
                let at = *name as usize;
                if let Some(before) = entry.variables.get(at)
                    && state.variables.get(at) != Some(before)
                    && let Some(facts) = Rc::make_mut(&mut state.variables).get_mut(at)
                {
                    *facts = *before;
                }
            }
        }
    }

    fn jump(&mut self, call: &Call<'a>) {
        let depth = call
            .args()
            .first()
            .and_then(|arg| arg.literal.as_deref()?.parse::<usize>().ok())
            .unwrap_or(1)
            .max(1);
        let Some(frame) = self.frames.last_mut() else {
            return;
        };
        let at = frame.loops.len().saturating_sub(depth);
        if let Some(jumps) = frame.loops.get_mut(at) {
            let state = self.state.take();
            if call.is(&["break"]) {
                jumps.breaks = join(jumps.breaks.take(), state);
            } else {
                jumps.continues = join(jumps.continues.take(), state);
            }
        }
    }

    fn switch(&mut self, call: &Call<'a>) {
        let Some(state) = &mut self.state else {
            return;
        };
        let texts: Vec<&str> = call
            .args()
            .iter()
            .filter_map(|arg| arg.literal.as_deref())
            .collect();
        if call.is(&["shopt"]) {
            let on = match texts.first() {
                Some(&"-s") => Switch::On,
                Some(&"-u") => Switch::Off,
                _ => return,
            };
            for name in texts {
                state.switches.set_name(name, on);
            }
            return;
        }
        let mut texts = texts.into_iter();
        while let Some(text) = texts.next() {
            let on = match text.chars().next() {
                Some('-') if text != "-" && text != "--" => Switch::On,
                Some('+') => Switch::Off,
                _ => return,
            };
            for letter in text.chars().skip(1) {
                if letter == 'o' {
                    state
                        .switches
                        .set_name(texts.next().unwrap_or_default(), on);
                } else {
                    state.switches.set_letter(letter, on);
                }
            }
        }
    }

    fn known_ends(&self, body: Id, entry: &State) -> Option<Ends> {
        self.known
            .get(&body)?
            .iter()
            .find(|(before, _)| before == entry)
            .map(|(_, ends)| ends.clone())
    }

    fn leave(&mut self, ends: Ends) {
        if let Some(outer) = self.frames.last_mut() {
            outer.exits = join(outer.exits.take(), ends.exits);
        }
        self.state = ends.after;
    }

    fn body(&mut self, body: Id) {
        if self.active.contains(&body) || self.active.len() >= DEEPEST_CALL {
            return;
        }
        let Some(mut entry) = self.state.clone() else {
            return;
        };
        if let Some(ends) = self.known_ends(body, &entry) {
            self.leave(ends);
            return;
        }
        let (runs, all) = self.entered.entry(body).or_default();
        *runs += 1;
        if *runs > self.separate_runs {
            self.steps += entry.variables.len().div_euclid(VARIABLES_A_STEP);
            *all = join(all.take(), Some(entry.clone()));
            if let Some(all) = all {
                entry.clone_from(all);
            }
            if let Some(ends) = self.known_ends(body, &entry) {
                self.leave(ends);
                return;
            }
            self.state = Some(entry.clone());
        }
        self.active.push(body);
        self.frames.push(Frame::default());
        self.inside(body);
        let frame = self.frames.pop().unwrap_or_default();
        _ = self.active.pop();
        let mut after = join(self.state.take(), frame.returns);
        if let Some(state) = &mut after {
            let variables = Rc::make_mut(&mut state.variables);
            for (name, before) in frame.locals {
                if let Some(facts) = variables.get_mut(name as usize) {
                    *facts = before;
                }
            }
        }
        let ends = Ends {
            after,
            exits: frame.exits,
        };
        let runs = self.known.entry(body).or_default();
        if runs.len() >= KEPT_RUNS {
            drop(runs.remove(0));
        }
        runs.push((entry, ends.clone()));
        self.leave(ends);
    }
}

#[cfg(test)]
mod tests {
    use super::Shape;
    use crate::testing::{places, with_script};
    use crate::tree::{Node, Role};

    fn shapes(text: &str) -> Vec<bool> {
        with_script("bash", text, |script| {
            let flow = script.flow().unwrap();
            script
                .params()
                .filter(|(id, _)| script.is_split(*id))
                .map(|(id, _)| {
                    flow.facts(id)
                        .is_some_and(|facts| facts.shape.is_one_word())
                })
                .collect()
        })
    }

    fn dead(text: &str) -> Vec<String> {
        with_script("bash", text, |script| {
            let flow = script.flow().unwrap();
            script
                .stmts()
                .filter(|(id, _)| !flow.is_reached(*id))
                .filter(|(id, _)| {
                    script.tree.role(*id) != Role::Command
                        && matches!(script.tree.node(*id), Some(Node::Stmt(_)))
                })
                .map(|(id, _)| script.source(id).trim_end_matches(';').to_owned())
                .collect()
        })
    }

    #[test]
    fn a_loop_variable_has_the_shape_of_its_items() {
        for (text, count) in [
            ("for x in a 'b'; do echo $x; done", 0),
            ("for x in 'a b' c; do echo $x; done", 1),
            ("y=a; for x in \"$y\" b; do echo $x; done", 0),
            ("y=a; for x in $y; do echo $x; done", 1),
            ("for x in {1..3}; do echo $x; done", 1),
            ("declare -i x; echo $x $UID", 0),
        ] {
            assert_eq!(places(2086, "bash", text).len(), count, "{text}");
        }
    }

    #[test]
    fn values_follow_the_paths_of_a_script() {
        assert_eq!(
            shapes("a=5\necho $a\na=$1\necho $a\na=x$((1))\necho $a"),
            [true, false, true]
        );
        assert_eq!(shapes("a=5; [ x ] && a=$1; echo $a"), [false]);
        assert_eq!(shapes("a=5; if x; then a=6; else a=b; fi; echo $a"), [true]);
        assert_eq!(
            shapes("a=5; for i in 1; do echo $a; a=\"$a b\"; done"),
            [false]
        );
        assert_eq!(shapes("a=5; (a=$1); echo $a; a= ; echo $a"), [true, false]);
        assert_eq!(
            shapes("declare -i n; n=$1; echo $n; unset n; echo $n"),
            [true, false]
        );
        assert_eq!(
            shapes("c=5; c=$1 cmd; echo $c; c=$c$c; echo $c"),
            [true, true]
        );
    }

    #[test]
    fn functions_run_where_they_are_called() {
        assert_eq!(
            shapes("f() { a=$1; }\na=5\necho $a\nf\necho $a"),
            [true, false]
        );
        assert_eq!(shapes("f() { local a; a=$1; }\na=5\nf\necho $a"), [true]);
        assert_eq!(shapes("f() { echo $a; }\na=5\nf\na=$1"), [true]);
        assert_eq!(shapes("f() { echo $a; }\na=5"), [true]);
        assert_eq!(
            shapes("f() { a=$1; }\ng() { local a=5; f; echo $a; }\ng\necho $a"),
            [true, false]
        );
        assert_eq!(shapes("f() { a=5; local a; }\nf\necho $a"), [true]);
        assert_eq!(
            shapes("f() { local a; declare -g a=5; echo $a; }\nf\necho $a"),
            [false, true]
        );
    }

    #[test]
    fn functions_that_nothing_can_run_are_lost() {
        for (text, lost) in [
            ("f() { a; }\nexit", true),
            ("f() { a; }", false),
            ("f() { a; }\nf\nexit", false),
            ("f() { a; }\nreturn", false),
            ("f() { a; }\nunset -f f", true),
            ("@test a {\n f() { a; }\n}", false),
            ("f() { a; }\nf() { b; }", true),
            ("f() { a; }\ng() { f; }\nexit", true),
        ] {
            let is_lost = with_script("bash", text, |script| {
                let first = script.events().functions["f"][0];
                script.flow().unwrap().is_lost(first)
            });
            assert_eq!(is_lost, lost, "{text}");
        }
    }

    #[test]
    fn functions_that_exist_at_the_end_start_from_there() {
        assert_eq!(shapes("f() { a=5; echo $a; }\nexit"), [false]);
        assert_eq!(
            shapes("f() { a=5; echo $a; }\nf() { b=5; echo $b; }"),
            [false, true]
        );
        assert_eq!(shapes("g() { echo $a; }\nf() { a=5; g; }"), [false]);
    }

    #[test]
    fn some_values_are_known_without_an_assignment() {
        assert_eq!(shapes("a=${#b}; echo $a; a=$#; echo $a"), [false, true]);
        assert_eq!(shapes("a=x{1,2}; echo $a; a=x{1; echo $a"), [false, true]);
        assert_eq!(shapes("a=5; : ${a:=$b}; echo $a"), [true, true]);
        assert_eq!(
            shapes("@test a {\n [ $status = $FLAGS_TRUE ]\n}\necho $status"),
            [true, true, false]
        );
        assert_eq!(shapes("h() { g; echo $x; }\ng() { h; }\nx=1\nh"), [true]);
    }

    #[test]
    fn code_after_an_exit_is_not_reached() {
        assert_eq!(dead("exit\necho a"), ["echo a"]);
        assert_eq!(dead("f() { exit; }\nf\necho a"), ["echo a"]);
        assert_eq!(
            dead("f() { return; }\nf || exit\necho a"),
            Vec::<String>::new()
        );
        assert_eq!(
            dead("case $1 in a) exit;; *) exit;; esac; echo b"),
            ["echo b"]
        );
        assert_eq!(
            dead("(exit); exit | x; y=$(exit); echo b"),
            Vec::<String>::new()
        );
        assert_eq!(dead("while x; do break; echo a; done; echo b"), ["echo a"]);
    }

    #[test]
    fn two_parts_make_one_shape() {
        assert!(Shape::NUMBER.then(Shape::NUMBER).is_number());
        assert!(Shape::NUMBER.then(Shape::NAME).is_one_word());
        assert!(!Shape::EMPTY.then(Shape::EMPTY).is_one_word());
        assert!(!Shape::NUMBER.then(Shape::ANY).is_one_word());
        assert!(Shape::EMPTY.then(Shape::NUMBER).is_number());
    }
}
