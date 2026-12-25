use regex::Regex;

use crate::ast::{Child, Node};
use crate::kind::Kind;

const INFINITE: usize = usize::MAX;

#[derive(Clone, Debug)]
pub enum Param<'a> {
    Value(Child<'a>),
    Names(Vec<&'a str>),
}

impl<'a> From<Child<'a>> for Param<'a> {
    fn from(child: Child<'a>) -> Self {
        Self::Value(child)
    }
}
impl<'a> From<Node<'a>> for Param<'a> {
    fn from(node: Node<'a>) -> Self {
        Self::Value(Child::Node(node))
    }
}
impl<'a> From<&'a str> for Param<'a> {
    fn from(name: &'a str) -> Self {
        Self::Value(Child::Sym(name))
    }
}
impl<'a> From<Vec<&'a str>> for Param<'a> {
    fn from(names: Vec<&'a str>) -> Self {
        Self::Names(names)
    }
}

impl<'a> Param<'a> {
    #[must_use]
    pub fn sym(&self) -> &'a str {
        match self {
            Self::Value(child) => child.sym().unwrap_or_default(),
            Self::Names(_) => "",
        }
    }

    #[must_use]
    pub fn matches(&self, element: Child<'_>) -> bool {
        match self {
            Self::Value(value) => *value == element,
            Self::Names(names) => element.sym().is_some_and(|name| names.contains(&name)),
        }
    }
}

pub type Callback<'a, 'e> = &'e dyn Fn(&str, Child<'a>, &[Param<'a>]) -> bool;

#[derive(Clone, Copy)]
pub struct Env<'a, 'e> {
    call: Callback<'a, 'e>,
    params: &'e [Param<'a>],
}

impl std::fmt::Debug for Env<'_, '_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Env")
            .field("params", &self.params)
            .finish_non_exhaustive()
    }
}

fn no_functions(name: &str, _: Child<'_>, _: &[Param<'_>]) -> bool {
    debug_assert!(false, "no function #{name}");
    false
}

impl<'a, 'e> Env<'a, 'e> {
    #[must_use]
    pub fn new(call: Callback<'a, 'e>, params: &'e [Param<'a>]) -> Self {
        Self { call, params }
    }
}

#[derive(Clone, Debug)]
pub enum Capture<'a> {
    One(Child<'a>),
    Many(Vec<Self>),
}

impl<'a> Capture<'a> {
    #[must_use]
    pub fn child(&self) -> Child<'a> {
        match self {
            Self::One(child) => *child,
            Self::Many(_) => Child::None,
        }
    }
    #[must_use]
    pub fn node(&self) -> Option<Node<'a>> {
        self.child().node()
    }
    #[must_use]
    pub fn sym(&self) -> &'a str {
        self.child().sym().unwrap_or_default()
    }
    #[must_use]
    pub fn nodes(&self) -> Vec<Node<'a>> {
        match self {
            Self::One(child) => child.node().into_iter().collect(),
            Self::Many(items) => items.iter().filter_map(Self::node).collect(),
        }
    }
}

type Captures<'a> = Vec<Capture<'a>>;

#[derive(Clone, Debug)]
enum Arg {
    Text(String),
    Set(Vec<String>),
    Param(usize),
}

#[derive(Clone, Debug)]
enum Pat {
    Any,
    Kinds(u128),
    Sym(String),
    Str(String),
    Number(String),
    Regex(Regex),
    Param(usize),
    Unify(usize),
    Seq(Vec<Self>),
    All(Vec<Self>),
    Union(Vec<Vec<Self>>),
    Not(Box<Self>),
    Parent(Box<Self>),
    Descend(Box<Self>),
    Capture(usize, Box<Self>),
    Predicate(String, Vec<Arg>),
    Call(String, Vec<Arg>),
    Repeat(Box<Self>, usize, usize, (usize, usize)),
    AnyOrder(Vec<Self>, Option<Option<usize>>),
    Rest,
}

impl Pat {
    fn arity(&self) -> (usize, usize) {
        match self {
            Self::Rest => (0, INFINITE),
            Self::Repeat(_, min, max, _) => (*min, *max),
            Self::Capture(_, inner) => inner.arity(),
            Self::AnyOrder(terms, rest) => (
                terms.len(),
                if rest.is_some() {
                    INFINITE
                } else {
                    terms.len()
                },
            ),
            Self::Union(branches) => {
                let arities: Vec<_> = branches.iter().map(|b| arity_of(b)).collect();
                (
                    arities.iter().map(|a| a.0).min().unwrap_or(1),
                    arities.iter().map(|a| a.1).max().unwrap_or(1),
                )
            }
            _ => (1, 1),
        }
    }

    fn head(&self) -> Option<Vec<Self>> {
        match self {
            Self::Rest => Some(vec![Self::Any, Self::Rest]),
            Self::Capture(_, inner) => inner.head().map(|_| vec![Self::Any, self.clone()]),
            Self::Union(branches) => branches
                .iter()
                .any(|b| b.first().is_some_and(|f| f.head().is_some()))
                .then(|| vec![Self::Union(branches.iter().map(|b| with_head(b)).collect())]),
            _ => None,
        }
    }
}

fn with_head(terms: &[Pat]) -> Vec<Pat> {
    match terms.first().and_then(Pat::head) {
        Some(mut head) => {
            head.extend_from_slice(&terms[1..]);
            head
        }
        None => terms.to_vec(),
    }
}

fn arity_of(terms: &[Pat]) -> (usize, usize) {
    terms.iter().map(Pat::arity).fold((0, 0), |sum, arity| {
        (sum.0 + arity.0, sum.1.saturating_add(arity.1))
    })
}

#[derive(Clone, Debug)]
pub struct Pattern {
    root: Pat,
    captures: usize,
    unified: usize,
}

struct Parser<'p> {
    text: &'p str,
    at: usize,
    captures: usize,
    names: Vec<String>,
}

impl<'p> Parser<'p> {
    fn rest(&self) -> &'p str {
        &self.text[self.at..]
    }

    fn skip(&mut self) {
        loop {
            let rest = self.rest();
            let trimmed = rest.trim_start();
            self.at += rest.len() - trimmed.len();
            let comment = trimmed.starts_with('#')
                && !trimmed[1..].starts_with(|c: char| c.is_ascii_alphabetic());
            if !comment {
                return;
            }
            self.at += trimmed.find('\n').unwrap_or(trimmed.len());
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        self.skip();
        let found = self.rest().starts_with(token);
        if found {
            self.at += token.len();
        }
        found
    }

    fn take(&mut self, accept: impl Fn(char) -> bool) -> &'p str {
        let rest = self.rest();
        let end = rest.find(|c| !accept(c)).unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    fn list(&mut self, close: &str) -> Vec<Pat> {
        let mut out = Vec::new();
        while !self.eat(close) {
            out.push(self.variadic());
        }
        out
    }

    fn variadic(&mut self) -> Pat {
        self.skip();
        if self.rest().starts_with("$<") {
            self.at += 1;
            let slot = self.slot();
            return Pat::Capture(slot, Box::new(self.any_order()));
        }
        if self.rest().starts_with('<') {
            return self.any_order();
        }
        if self.eat("$...") {
            return Pat::Capture(self.slot(), Box::new(Pat::Rest));
        }
        if self.eat("...") {
            return Pat::Rest;
        }
        let from = self.captures;
        let term = self.term();
        let (min, max) = match self.rest().chars().next() {
            Some('?') => (0, 1),
            Some('*') => (0, INFINITE),
            Some('+') => (1, INFINITE),
            _ => return term,
        };
        self.at += 1;
        Pat::Repeat(Box::new(term), min, max, (from, self.captures))
    }

    fn any_order(&mut self) -> Pat {
        self.eat("<");
        let mut terms = Vec::new();
        let mut rest = None;
        while !self.eat(">") {
            if self.eat("$...") {
                rest = Some(Some(self.slot()));
            } else if self.eat("...") {
                rest = Some(None);
            } else {
                terms.push(self.term());
            }
        }
        Pat::AnyOrder(terms, rest)
    }

    const fn slot(&mut self) -> usize {
        self.captures += 1;
        self.captures - 1
    }

    fn union(&mut self) -> Pat {
        let start = self.captures;
        let mut most = start;
        let mut branches = vec![Vec::new()];
        let mut separated = false;
        while !self.eat("}") {
            if self.eat("|") {
                separated = true;
                most = most.max(self.captures);
                self.captures = start;
                branches.push(Vec::new());
            } else {
                let from = self.captures;
                let term = self.variadic();
                let used = self.captures - from;
                if let Some(last) = branches.last_mut() {
                    last.push((term, used));
                }
            }
        }
        if separated {
            self.captures = most.max(self.captures);
            return Pat::Union(
                branches
                    .into_iter()
                    .map(|b| b.into_iter().map(|t| t.0).collect())
                    .collect(),
            );
        }
        let terms = branches.pop().unwrap_or_default();
        let used = terms.iter().map(|t| t.1).max().unwrap_or(0);
        let mut offset = start;
        let branches = terms
            .into_iter()
            .map(|(mut term, count)| {
                shift(&mut term, offset - start);
                offset += count;
                vec![term]
            })
            .collect();
        self.captures = start + used;
        Pat::Union(branches)
    }

    fn args(&mut self) -> Vec<Arg> {
        let mut out = Vec::new();
        if !self.rest().starts_with('(') {
            return out;
        }
        self.at += 1;
        while !self.eat(")") {
            self.eat(",");
            let arg = match self.term() {
                Pat::Sym(text) | Pat::Str(text) | Pat::Number(text) => Arg::Text(text),
                Pat::Param(index) => Arg::Param(index),
                Pat::Union(branches) => Arg::Set(
                    branches
                        .into_iter()
                        .flatten()
                        .filter_map(|pat| match pat {
                            Pat::Sym(text) | Pat::Str(text) => Some(text),
                            _ => None,
                        })
                        .collect(),
                ),
                other => panic!("argument {other:?} in {}", self.text),
            };
            out.push(arg);
        }
        out
    }

    fn term(&mut self) -> Pat {
        self.skip();
        let Some(first) = self.rest().chars().next() else {
            panic!("pattern ends early: {}", self.text);
        };
        self.at += first.len_utf8();
        match first {
            '(' => Pat::Seq(with_head(&self.list(")"))),
            '[' => Pat::All(self.list("]")),
            '{' => self.union(),
            '!' => Pat::Not(Box::new(self.term())),
            '^' => Pat::Parent(Box::new(self.term())),
            '`' => Pat::Descend(Box::new(self.term())),
            '$' => {
                let slot = self.slot();
                Pat::Capture(slot, Box::new(self.term()))
            }
            ':' => Pat::Sym(if self.rest().starts_with("[]=") {
                self.at += 3;
                "[]=".to_owned()
            } else if self.rest().starts_with("[]") {
                self.at += 2;
                "[]".to_owned()
            } else {
                self.take(|c| c.is_alphanumeric() || "_+@$*/?!<>=~|%^&-".contains(c))
                    .to_owned()
            }),
            '"' => {
                let text = self.take(|c| c != '"').to_owned();
                self.at += 1;
                Pat::Str(text)
            }
            '/' => self.regexp(),
            '%' => {
                let digits = self.take(|c| c.is_ascii_digit());
                if self.rest().starts_with(|c: char| c.is_ascii_alphabetic()) {
                    let name = self.take(|c| c.is_ascii_alphanumeric() || c == '_');
                    return Pat::Call(name.to_owned(), Vec::new());
                }
                Pat::Param(digits.parse().unwrap_or(1) - 1)
            }
            '_' => {
                let name = self.take(|c| c.is_ascii_alphanumeric() || c == '_');
                if name.is_empty() {
                    return Pat::Any;
                }
                let index = self.names.iter().position(|n| n == name);
                Pat::Unify(index.unwrap_or_else(|| {
                    self.names.push(name.to_owned());
                    self.names.len() - 1
                }))
            }
            '#' => {
                let mut name = self
                    .take(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':' || c == '.')
                    .to_owned();
                name.push_str(self.suffix());
                Pat::Call(name, self.args())
            }
            '0'..='9' | '-' | '+' => {
                let digits = self.take(|c| c.is_ascii_digit() || c == '.');
                Pat::Number(format!("{first}{digits}"))
            }
            _ => {
                self.at -= first.len_utf8();
                self.word()
            }
        }
    }

    fn suffix(&mut self) -> &'p str {
        let rest = self.rest();
        let size = usize::from(rest.starts_with(['?', '!']));
        self.at += size;
        &rest[..size]
    }

    fn word(&mut self) -> Pat {
        let name = self
            .take(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            .replace('-', "_");
        assert!(
            !name.is_empty(),
            "unexpected text at {} in {}",
            self.at,
            self.text
        );
        if self.rest().starts_with('?') {
            self.at += 1;
            return Pat::Predicate(name, self.args());
        }
        if name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Pat::Call(name, Vec::new());
        }
        let name = if name == "defined" { "defined?" } else { &name };
        let mask = Kind::ALL
            .iter()
            .filter(|kind| kind.name() == name || kind.group() == Some(name))
            .fold(0, |mask, kind| mask | bit(*kind));
        assert!(mask != 0, "node type {name} in {}", self.text);
        Pat::Kinds(mask)
    }

    fn regexp(&mut self) -> Pat {
        let rest = self.rest();
        let mut escaped = false;
        let end = rest
            .find(|c| {
                let close = c == '/' && !escaped;
                escaped = c == '\\' && !escaped;
                close
            })
            .unwrap_or(rest.len());
        self.at += end + 1;
        let options = self.take(|c| "imx".contains(c));
        let body = rest[..end].replace("\\/", "/").replace("\\Z", "\\z");
        let flags = options.replace('m', "s");
        let text = if flags.is_empty() {
            format!("(?m){body}")
        } else {
            format!("(?m{flags}){body}")
        };
        match Regex::new(&text) {
            Ok(regex) => Pat::Regex(regex),
            Err(error) => panic!("{error}"),
        }
    }
}

fn shift(pat: &mut Pat, by: usize) {
    match pat {
        Pat::Capture(slot, inner) => {
            *slot -= by;
            shift(inner, by);
        }
        Pat::Seq(terms) | Pat::All(terms) => terms.iter_mut().for_each(|t| shift(t, by)),
        Pat::AnyOrder(terms, rest) => {
            terms.iter_mut().for_each(|t| shift(t, by));
            if let Some(Some(slot)) = rest {
                *slot -= by;
            }
        }
        Pat::Union(branches) => branches.iter_mut().flatten().for_each(|t| shift(t, by)),
        Pat::Not(inner) | Pat::Parent(inner) | Pat::Descend(inner) => shift(inner, by),
        Pat::Repeat(inner, _, _, range) => {
            range.0 -= by;
            range.1 -= by;
            shift(inner, by);
        }
        _ => {}
    }
}

const fn bit(kind: Kind) -> u128 {
    1 << (kind as u8)
}

struct Run<'a, 'e> {
    env: Env<'a, 'e>,
    captures: Captures<'a>,
    unified: Vec<Option<Child<'a>>>,
}

#[derive(Clone, Copy)]
enum Element<'a> {
    Head(Node<'a>),
    Child(Child<'a>),
}

impl<'a> Element<'a> {
    const fn node(self) -> Option<Node<'a>> {
        match self {
            Self::Head(node) => Some(node),
            Self::Child(child) => child.node(),
        }
    }
    fn child(self) -> Child<'a> {
        match self {
            Self::Head(node) => Child::Sym(node.kind().name()),
            Self::Child(child) => child,
        }
    }
}

impl<'a> Run<'a, '_> {
    fn args(&self, args: &'a [Arg]) -> Vec<Param<'a>> {
        args.iter()
            .map(|arg| match arg {
                Arg::Text(text) => Param::Value(Child::Sym(text)),
                Arg::Set(names) => Param::Names(names.iter().map(String::as_str).collect()),
                Arg::Param(index) => self.env.params[*index].clone(),
            })
            .collect()
    }

    fn test(&mut self, pat: &'a Pat, element: Element<'a>) -> bool {
        match pat {
            Pat::Any => true,
            Pat::Kinds(mask) => element.node().is_some_and(|n| mask & bit(n.kind()) != 0),
            Pat::Sym(name) => element.child().sym() == Some(name),
            Pat::Str(text) => element.child().str() == Some(text),
            Pat::Number(text) => match element.child() {
                Child::Int(_) => element.child().int() == crate::ast::parse_int(text),
                Child::Float(_) => element.child().float() == text.parse().ok(),
                _ => false,
            },
            Pat::Regex(regex) => {
                let child = element.child();
                child
                    .sym()
                    .or_else(|| child.str())
                    .is_some_and(|text| regex.is_match(text))
            }
            Pat::Param(index) => self.env.params[*index].matches(element.child()),
            Pat::Unify(index) => match self.unified[*index] {
                Some(value) => value == element.child(),
                None => {
                    self.unified[*index] = Some(element.child());
                    true
                }
            },
            Pat::Seq(terms) => element
                .node()
                .is_some_and(|node| self.sequence(terms, node)),
            Pat::All(terms) => terms.iter().all(|term| self.test(term, element)),
            Pat::Union(branches) => branches.iter().any(|branch| {
                let saved = self.unified.clone();
                let matched = branch.iter().all(|term| self.test(term, element));
                if !matched {
                    self.unified = saved;
                }
                matched
            }),
            Pat::Not(inner) => !self.test(inner, element),
            Pat::Parent(inner) => element
                .node()
                .and_then(Node::parent)
                .is_some_and(|parent| self.test(inner, Element::Child(Child::Node(parent)))),
            Pat::Descend(inner) => match element.node() {
                Some(node) => self.descend(inner, node),
                None => self.test(inner, element),
            },
            Pat::Capture(slot, inner) => {
                self.captures[*slot] = Capture::One(element.child());
                self.test(inner, element)
            }
            Pat::Predicate(name, args) => {
                let args = self.args(args);
                predicate(name, element.child(), &args)
                    .unwrap_or_else(|| (self.env.call)(name, element.child(), &args))
            }
            Pat::Call(name, args) => {
                let args = self.args(args);
                if name == "global_const?" {
                    return element.node().is_some_and(|node| {
                        node.is(Kind::Const)
                            && args[0].matches(node.child(1))
                            && node.node(0).is_none_or(|n| n.is(Kind::Cbase))
                    });
                }
                (self.env.call)(name, element.child(), &args)
            }
            Pat::Repeat(..) | Pat::AnyOrder(..) | Pat::Rest => {
                unreachable!("a variadic term outside a sequence")
            }
        }
    }

    fn descend(&mut self, pat: &'a Pat, node: Node<'a>) -> bool {
        self.test(pat, Element::Child(Child::Node(node)))
            || node.children().any(|child| match child {
                Child::Node(child) => self.descend(pat, child),
                other => self.test(pat, Element::Child(other)),
            })
    }

    fn sequence(&mut self, terms: &'a [Pat], node: Node<'a>) -> bool {
        self.terms(terms, node, 0, (0, 0)).is_some()
    }

    fn terms(
        &mut self,
        terms: &'a [Pat],
        node: Node<'a>,
        mut at: usize,
        after: (usize, usize),
    ) -> Option<usize> {
        let total = node.child_count() + 1;
        let mut left = arity_of(terms);
        left = (left.0 + after.0, left.1.saturating_add(after.1));
        let size = total - at;
        if size < left.0 || size > left.1 {
            return None;
        }
        for (index, term) in terms.iter().enumerate() {
            let rest = arity_of(&terms[index + 1..]);
            let rest = (rest.0 + after.0, rest.1.saturating_add(after.1));
            at = self.advance(term, node, at, rest)?;
        }
        Some(at)
    }

    fn element(node: Node<'a>, at: usize) -> Element<'a> {
        match at.checked_sub(1) {
            None => Element::Head(node),
            Some(index) => Element::Child(node.child(index)),
        }
    }

    fn advance(
        &mut self,
        term: &'a Pat,
        node: Node<'a>,
        at: usize,
        rest: (usize, usize),
    ) -> Option<usize> {
        let total = node.child_count() + 1;
        let most = (total - at).checked_sub(rest.0)?;
        let enough = |matched: usize, min: usize| {
            matched >= min && (rest.1 == INFINITE || total - at - matched <= rest.1)
        };
        match term {
            Pat::Rest => Some(at + most),
            Pat::Capture(slot, inner) if inner.arity() != (1, 1) => {
                let end = self.advance(inner, node, at, rest)?;
                self.captures[*slot] = Capture::Many(
                    (at..end)
                        .map(|i| Capture::One(Self::element(node, i).child()))
                        .collect(),
                );
                Some(end)
            }
            Pat::Repeat(inner, min, max, (from, to)) => {
                let mut collected: Vec<Vec<Capture<'a>>> = vec![Vec::new(); to - from];
                let limit = most.min(*max);
                let mut matched = 0;
                while matched < limit && self.test(inner, Self::element(node, at + matched)) {
                    for (slot, items) in collected.iter_mut().enumerate() {
                        items.push(self.captures[from + slot].clone());
                    }
                    matched += 1;
                }
                if matched < limit && !enough(matched, *min) {
                    return None;
                }
                for (slot, items) in collected.into_iter().enumerate() {
                    self.captures[from + slot] = Capture::Many(items);
                }
                Some(at + matched)
            }
            Pat::AnyOrder(terms, other) => {
                let mut used = vec![false; terms.len()];
                let mut others = Vec::new();
                let limit = if other.is_some() { most } else { terms.len() };
                let mut matched = 0;
                while matched < limit {
                    let element = Self::element(node, at + matched);
                    let hit = terms
                        .iter()
                        .enumerate()
                        .find(|(i, term)| !used[*i] && self.test(term, element))
                        .map(|(i, _)| i);
                    match hit {
                        Some(index) => used[index] = true,
                        None if other.is_some() => others.push(Capture::One(element.child())),
                        None => return None,
                    }
                    matched += 1;
                }
                if used.contains(&false) {
                    return None;
                }
                if let Some(Some(slot)) = other {
                    self.captures[*slot] = Capture::Many(others);
                }
                Some(at + matched)
            }
            Pat::Union(branches)
                if branches.iter().any(|b| b.len() != 1) || term.arity() != (1, 1) =>
            {
                branches.iter().find_map(|branch| {
                    let saved = self.unified.clone();
                    let end = self.terms(branch, node, at, rest);
                    if end.is_none() {
                        self.unified = saved;
                    }
                    end
                })
            }
            _ => self.test(term, Self::element(node, at)).then_some(at + 1),
        }
    }
}

fn predicate(name: &str, element: Child<'_>, args: &[Param<'_>]) -> Option<bool> {
    if name == "nil" {
        return Some(element.is_none());
    }
    if name == "equal" {
        return Some(match (element, args.first()) {
            (Child::Node(node), Some(Param::Value(Child::Node(other)))) => node.same(*other),
            _ => false,
        });
    }
    let Some(node) = element.node() else {
        return Some(match (name, element) {
            ("empty", Child::Sym(text)) => text.is_empty(),
            ("empty", Child::Str(bytes)) => bytes.is_empty(),
            _ => false,
        });
    };
    if let Some(kind) = name.strip_suffix("_type") {
        let kind = if kind == "defined" { "defined?" } else { kind };
        return Some(node.kind().name() == kind || node.kind().group() == Some(kind));
    }
    Some(match name {
        "literal" => node.is_literal(),
        "basic_literal" => node.is_basic_literal(),
        "recursive_literal" => node.is_recursive_literal(),
        "recursive_basic_literal" => node.is_recursive_basic_literal(),
        "truthy_literal" => node.kind().is_truthy_literal(),
        "falsey_literal" => node.kind().is_falsey_literal(),
        "variable" => node.kind().is_variable(),
        "reference" => node.kind().is_reference(),
        "equals_asgn" => node.kind().is_equals_asgn(),
        "assignment" => node.is_assignment(),
        "setter_method" => node.is_setter_method(),
        "operator_method" => node.is_operator_method(),
        "comparison_method" => node.is_comparison_method(),
        "parenthesized" => node.is_parenthesized(),
        "arguments" => node.has_arguments(),
        "ternary" => node.is_ternary(),
        "prefix_not" => node.is_prefix_not(),
        "semantic_operator" => node.is_semantic_operator(),
        "root" => node.is_root(),
        "modifier_form" => node.is_modifier_form(),
        "lambda" => node.is_lambda(),
        "proc" => node.is_proc(),
        "lambda_or_proc" => node.is_lambda_or_proc(),
        "braces" => node.is_braces(),
        "bare_access_modifier" => node.is_bare_access_modifier(),
        "class_constructor" => node.is_class_constructor(),
        "single_line" => node.is_single_line(),
        "multiline" => node.is_multiline(),
        "guard_clause" => node.is_guard_clause(),
        "heredoc" => node.is_heredoc(),
        "empty" => node.child_count() == 0,
        _ => return None,
    })
}

impl Pattern {
    #[must_use]
    pub fn new(text: &str) -> Self {
        let mut parser = Parser {
            text,
            at: 0,
            captures: 0,
            names: Vec::new(),
        };
        let root = parser.term();
        parser.skip();
        assert!(parser.rest().is_empty(), "text after the pattern {text}");
        Self {
            root,
            captures: parser.captures,
            unified: parser.names.len(),
        }
    }

    #[must_use]
    pub fn run<'a>(&'a self, element: Child<'a>, env: Env<'a, '_>) -> Option<Vec<Capture<'a>>> {
        let mut run = Run {
            env,
            captures: vec![Capture::One(Child::None); self.captures],
            unified: vec![None; self.unified],
        };
        run.test(&self.root, Element::Child(element))
            .then_some(run.captures)
    }

    #[must_use]
    pub fn captures<'a>(&'a self, node: Node<'a>) -> Option<Vec<Capture<'a>>> {
        self.run(Child::Node(node), Env::new(&no_functions, &[]))
    }

    #[must_use]
    pub fn matches(&self, node: Node<'_>) -> bool {
        self.captures(node).is_some()
    }

    #[must_use]
    pub fn matches_with<'a>(
        &'a self,
        node: Node<'a>,
        call: Callback<'a, '_>,
        params: &[Param<'a>],
    ) -> Option<Vec<Capture<'a>>> {
        self.run(Child::Node(node), Env::new(call, params))
    }

    pub fn search<'a>(
        &'a self,
        node: Node<'a>,
    ) -> impl Iterator<Item = (Node<'a>, Vec<Capture<'a>>)> {
        node.each_node()
            .filter_map(move |n| self.captures(n).map(|found| (n, found)))
    }
}

#[macro_export]
macro_rules! patterns {
    ($($(#[$meta:meta])* $name:ident = $text:expr;)*) => {
        $($(#[$meta])* static $name: std::sync::LazyLock<$crate::pattern::Pattern> =
            std::sync::LazyLock::new(|| $crate::pattern::Pattern::new($text));)*
    };
}
