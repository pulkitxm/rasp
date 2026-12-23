use std::borrow::Cow;
use std::collections::HashSet;

use super::flow::{bare, is_assign_op, plain};
use super::options::read_names;
use super::reader;
use super::tree::{Id, Tree};
use super::words::{
    assign_name, before_comment, brace_spans, compares, element_depths, gap, index_stop, is_field,
    is_name, leading_text, literal, loose_sum, outside, param_name, split_name,
};
use crate::ast::{
    ArithmExpr, Assign, Command, DeclClause, Loop, ParamExp, TestExpr, Word, WordPart,
};
use crate::lexer::MASK;
use crate::token::Token;
use crate::walk::Node;

pub(super) struct Use<'a> {
    pub(super) name: Cow<'a, str>,
    pub(super) span: (usize, usize),
    pub(super) safe: bool,
    pub(super) at: Id,
    pub(super) order: usize,
}

const RUN_RESULTS: &[&str] = &["status", "output", "lines"];
const TEST_RESULTS: &[&str] = &["status", "output", "lines", "stderr", "stderr_lines"];

pub(super) struct Vars<'a> {
    pub(super) assigned: Vec<Use<'a>>,
    pub(super) read: Vec<Use<'a>>,
    pub(super) guarded: HashSet<Cow<'a, str>>,
    pub(super) defaults: Vec<Use<'a>>,
    pub(super) named: HashSet<&'a str>,
    pub(super) exports: bool,
    maps: HashSet<&'a str>,
    commented: HashSet<Id>,
    unread: HashSet<Id>,
    nested: HashSet<Id>,
    at: Id,
    events: usize,
}

pub(super) fn assigned<'a>(tree: &Tree<'a>) -> HashSet<Cow<'a, str>> {
    let vars = collect(tree);
    let mut names = vars.guarded;
    names.extend(vars.assigned.into_iter().map(|used| used.name));
    names
}

fn shebang_exports(script: &str) -> bool {
    let line = script.lines().next().unwrap_or_default();
    let words = line.split_ascii_whitespace().skip(1);
    let mut flags = words.filter_map(|word| word.strip_prefix('-'));
    line.starts_with("#!") && flags.any(|flags| !flags.starts_with('-') && flags.contains('a'))
}

pub(super) fn collect<'a>(tree: &Tree<'a>) -> Vars<'a> {
    let mut vars = Vars {
        assigned: Vec::new(),
        read: Vec::new(),
        guarded: HashSet::new(),
        defaults: Vec::new(),
        named: HashSet::new(),
        exports: shebang_exports(tree.src),
        maps: HashSet::new(),
        commented: HashSet::new(),
        unread: HashSet::new(),
        nested: HashSet::new(),
        at: 0,
        events: 0,
    };
    for id in 0..tree.len() {
        if matches!(tree.node(id), Node::Command(Command::Let(_)))
            && let Some(last) = tree.children(id).last()
            && before_comment(tree, last)
        {
            _ = vars.commented.insert(last);
            let mut id = last;
            while id < tree.after(last) {
                let expands = matches!(tree.node(id), Node::Part(part)
                    if !matches!(part, WordPart::Param(param) if param.naked_index()));
                if expands {
                    id = tree.after(id);
                } else {
                    _ = vars.unread.insert(id);
                    id += 1;
                }
            }
        }
        if let Node::Command(Command::Decl(decl)) = tree.node(id)
            && has_flag(decl, 'A')
        {
            vars.maps.extend(decl.args.iter().filter_map(assign_name));
        }
        if matches!(tree.node(id), Node::Array(_)) {
            let inner = element_depths(tree, id).into_iter();
            vars.nested.extend(
                inner
                    .filter(|(_, depth, _)| *depth > 0)
                    .map(|(id, _, _)| id),
            );
        }
    }
    if tree.has_tests() {
        vars.guarded
            .extend(TEST_RESULTS.iter().map(|name| Cow::from(*name)));
    }
    vars.visit(tree, 0);
    vars
}

fn flags(decl: &DeclClause) -> impl Iterator<Item = &str> {
    decl.args
        .iter()
        .filter(|arg| arg.naked && arg.name.is_none())
        .filter_map(|arg| arg.value.as_ref().and_then(plain))
        .filter(|flag| flag.starts_with('-'))
}

pub(super) fn generated<'a>(args: &[(Id, &'a Word)]) -> Option<(Id, &'a str)> {
    let flag = args.iter().position(|(_, word)| {
        plain(word).is_some_and(|flag| {
            flag.starts_with('-') && !flag.starts_with("--") && flag.ends_with('V')
        })
    })?;
    let (id, word) = args.get(flag + 1)?;
    Some((*id, plain(word).filter(|name| is_name(name))?))
}

fn has_flag(decl: &DeclClause, flag: char) -> bool {
    flags(decl).any(|text| text.contains(flag))
}

fn in_index(tree: &Tree<'_>, id: Id) -> bool {
    let mut inner = id;
    for id in tree.ancestors(id) {
        match tree.node(id) {
            Node::Part(WordPart::Param(param)) if !param.naked_index() => {
                return param.index.is_some()
                    && tree
                        .children(id)
                        .find(|id| matches!(tree.node(*id), Node::Arithm(_)))
                        == Some(inner);
            }
            Node::Part(WordPart::Param(_) | WordPart::Double(_))
            | Node::Arithm(_)
            | Node::Word(_) => {}
            _ => return false,
        }
        inner = id;
    }
    false
}

fn index_names<'a>(tree: &Tree<'a>, id: Id) -> Vec<&'a str> {
    let index = tree
        .children(id)
        .find(|id| matches!(tree.node(*id), Node::Arithm(_)));
    let Some(index) = index else {
        return Vec::new();
    };
    let (mut start, stop) = tree.span(index);
    let mut pieces = Vec::new();
    let mut id = index;
    while id < tree.after(index) {
        if matches!(tree.node(id), Node::Part(part)
            if !matches!(part, WordPart::Lit(_) | WordPart::Single(_) | WordPart::Double(_))
                && !matches!(part, WordPart::Param(param) if param.naked_index()))
        {
            let (from, to) = tree.span(id);
            pieces.push((start, from));
            start = to;
            id = tree.after(id);
        } else {
            id += 1;
        }
    }
    pieces.push((start, stop));
    pieces
        .into_iter()
        .flat_map(|piece| {
            tree.text(piece)
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        })
        .map(|name| name.trim_start_matches(|c: char| c.is_ascii_digit()))
        .filter(|name| !name.is_empty())
        .collect()
}

fn names_in(text: &str) -> impl Iterator<Item = &str> {
    text.split('$').skip(1).filter_map(|rest| {
        let rest = rest.strip_prefix('{').unwrap_or(rest);
        let stop = rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(rest.len());
        rest.get(..stop).filter(|name| is_name(name))
    })
}

fn loose_name<'a>(tree: &Tree<'a>, id: Id) -> Option<&'a str> {
    let text = tree.text(tree.span(id));
    leading_name(text.trim_start_matches(['+', '-', '"', '\'', ' ']))
}

pub(super) fn leading_name(text: &str) -> Option<&str> {
    let size = text
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(text.len());
    text.get(..size).filter(|name| is_name(name))
}

fn literals<'a>(word: &'a Word) -> impl Iterator<Item = &'a str> {
    let part = |part: &'a WordPart| -> Vec<&'a str> {
        match part {
            WordPart::Lit(lit) => vec![lit.value.as_str()],
            WordPart::Single(single) => vec![single.value.as_str()],
            WordPart::Double(double) => double
                .parts
                .iter()
                .filter_map(|part| match part {
                    WordPart::Lit(lit) => Some(lit.value.as_str()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    };
    word.parts.iter().flat_map(part)
}

pub(super) fn has_fallback(param: &ParamExp) -> bool {
    param
        .exp
        .as_ref()
        .is_some_and(|exp| guards(exp.op) || matches!(exp.op, Token::Assgn | Token::ColAssgn))
}

const fn guards(op: Token) -> bool {
    matches!(
        op,
        Token::Plus
            | Token::ColPlus
            | Token::Minus
            | Token::ColMinus
            | Token::Quest
            | Token::ColQuest
            | Token::Assgn
            | Token::ColAssgn
    )
}

const fn compares_numbers(op: Token) -> bool {
    matches!(
        op,
        Token::TsEql | Token::TsNeq | Token::TsLeq | Token::TsGeq | Token::TsLss | Token::TsGtr
    )
}

pub(super) fn name_span(tree: &Tree<'_>, id: Id, assign: &Assign) -> (usize, usize) {
    let (start, _) = tree.span(id);
    let stop = assign
        .name
        .as_ref()
        .map_or(start, |name| tree.joined(name.end.offset() as usize));
    let stop = assign.index.as_ref().map_or(stop, |index| {
        index_stop(tree.src, index.end().offset() as usize)
    });
    (start, stop)
}

fn target(expr: &ArithmExpr) -> Option<&str> {
    let ArithmExpr::Word(word) = expr else {
        return None;
    };
    let name = match word.parts.as_slice() {
        [WordPart::Lit(lit)] => lit.value.as_str(),
        [WordPart::Param(param)] if param.naked_index() => param_name(param)?,
        _ => return None,
    };
    is_name(name).then_some(name)
}

fn coprocess_span(tree: &Tree<'_>, id: Id) -> (usize, usize) {
    let (start, mut stop) = tree.span(id);
    if let Some(parent) = tree.parent(id)
        && let Node::Stmt(stmt) = tree.node(parent)
        && let Some(redirect) = stmt.redirs.last()
    {
        stop = stop.max(redirect.word.end().offset() as usize);
    }
    let rest = tree.src.get(stop..).unwrap_or_default();
    let after = rest.trim_start_matches([' ', '\t']);
    (start, stop + rest.len() - after.len())
}

impl<'a> Vars<'a> {
    fn assign(&mut self, name: impl Into<Cow<'a, str>>, span: (usize, usize)) {
        let used = Use {
            name: name.into(),
            span,
            safe: false,
            at: self.at,
            order: self.next_order(),
        };
        self.assigned.push(used);
    }

    fn provide(&mut self, names: &'static [&'static str], span: (usize, usize)) {
        self.guarded
            .extend(names.iter().map(|name| Cow::from(*name)));
        for name in names {
            let used = Use {
                name: (*name).into(),
                span,
                safe: false,
                at: self.at,
                order: self.next_order(),
            };
            self.defaults.push(used);
        }
    }

    const fn next_order(&mut self) -> usize {
        self.events += 1;
        self.events
    }

    fn read(&mut self, name: impl Into<Cow<'a, str>>, span: (usize, usize), safe: bool) {
        let used = Use {
            name: name.into(),
            span,
            safe,
            at: self.at,
            order: self.next_order(),
        };
        self.read.push(used);
    }

    fn visit(&mut self, tree: &Tree<'a>, id: Id) {
        let last = matches!(
            tree.node(id),
            Node::Part(WordPart::Param(_))
                | Node::Assign(_)
                | Node::Arithm(ArithmExpr::Binary(_))
                | Node::Command(Command::Decl(_))
        );
        if !last {
            self.node(tree, id);
        }
        if let Node::Command(Command::TestDecl(_)) = tree.node(id) {
            self.at = id;
            self.provide(TEST_RESULTS, tree.span(id));
            for body in tree.children(id).skip(1) {
                self.visit(tree, body);
            }
            return;
        }
        let redirect = |id: &Id| matches!(tree.node(*id), Node::Redirect(_));
        for child in tree.children(id).filter(redirect) {
            self.visit(tree, child);
        }
        for child in tree.children(id).filter(|id| !redirect(id)) {
            self.visit(tree, child);
        }
        if last {
            self.node(tree, id);
        }
    }

    fn node(&mut self, tree: &Tree<'a>, id: Id) {
        self.at = id;
        match tree.node(id) {
            Node::Part(part) => self.part(tree, id, part),
            Node::Arithm(expr) => self.arithm(tree, id, expr),
            Node::Assign(assign) => {
                let command = tree.parent(id).map(|id| (id, tree.node(id)));
                let prefix = match command {
                    Some((_, Node::Command(Command::Call(call)))) => !call.args.is_empty(),
                    Some((parent, Node::Command(Command::Decl(decl)))) => tree
                        .children(parent)
                        .take(decl.assigns.len())
                        .any(|at| at == id),
                    _ => return,
                };
                if matches!(command, Some((_, Node::Command(Command::Call(_))))) && !prefix {
                    self.assignment(tree, id, assign);
                } else if prefix
                    && assign.append
                    && let Some(name) = assign_name(assign)
                {
                    self.read(name, name_span(tree, id, assign), false);
                }
            }
            Node::Redirect(redir) => {
                if let Some(fd) = &redir.fd
                    && let Some(name) = fd
                        .value
                        .strip_prefix('{')
                        .and_then(|fd| fd.strip_suffix('}'))
                {
                    if plain(&redir.word) == Some("-") {
                        self.read(name, tree.span(id), false);
                    } else {
                        self.assign(name, tree.span(id));
                    }
                }
            }
            Node::Test(expr) => self.test(tree, id, expr),
            Node::Command(cmd) => self.command(tree, id, cmd),
            _ => {}
        }
    }

    fn part(&mut self, tree: &Tree<'a>, id: Id, part: &'a WordPart) {
        if let WordPart::Glob(glob) = part
            && glob.word.is_none()
        {
            for name in names_in(&glob.pattern.value) {
                self.read(name, tree.span(id), false);
            }
        }
        if self.unread.contains(&id) {
            return;
        }
        let WordPart::Param(param) = part else {
            return;
        };
        let numbered = |name: &&str| name.bytes().all(|byte| byte.is_ascii_digit());
        let Some(name) = param_name(param).filter(|name| is_name(name) || numbered(name)) else {
            return;
        };
        if param.names.is_some() {
            return;
        }
        if param.index.is_some() && !param.naked_index() {
            let (start, stop) = tree.span(id);
            for name in index_names(tree, id) {
                self.read(name, (start + 2, stop - 1), true);
            }
        }
        let nested = tree.ancestors(id).any(|id| {
            matches!(tree.node(id), Node::Part(WordPart::Param(outer))
                if !outer.naked_index()
                    && (param_name(outer) != Some(name)
                        || (outer.index.is_none()
                            && outer.exp.as_ref().is_some_and(|exp| guards(exp.op)))))
        });
        let field = is_field(param);
        let op = param.exp.as_ref().map(|exp| exp.op).filter(|_| !field);
        let indexed = param.index.is_some();
        let sets = matches!(op, Some(Token::Assgn | Token::ColAssgn));
        let adds = matches!(op, Some(Token::Plus | Token::ColPlus));
        let safe = nested || (op.is_some_and(guards) && !(indexed && (sets || adds)));
        if param.naked_index() && (is_target(tree, id) || in_index(tree, id)) {
            return;
        }
        if sets && !indexed {
            _ = self.guarded.insert(name.into());
            self.read(name, tree.span(id), safe);
            let used = Use {
                name: name.into(),
                span: tree.span(id),
                safe: false,
                at: id,
                order: self.next_order(),
            };
            self.defaults.push(used);
            return;
        }
        self.read(name, tree.span(id), safe);
    }

    fn is_index(&self, tree: &Tree<'a>, id: Id) -> bool {
        let mut inner = id;
        for id in tree.ancestors(id) {
            if self.nested.contains(&id) {
                return true;
            }
            let owner = match tree.node(id) {
                Node::Arithm(_) => {
                    inner = id;
                    continue;
                }
                Node::Assign(assign) => assign_name(assign),
                Node::Part(WordPart::Param(param)) if param.slice.is_none() => param_name(param),
                Node::Elem(_) => tree
                    .ancestors(id)
                    .find_map(|id| match tree.node(id) {
                        Node::Assign(assign) => Some(assign),
                        _ => None,
                    })
                    .and_then(assign_name),
                _ => None,
            };
            return owner.is_some_and(|name| self.maps.contains(name))
                && matches!(tree.node(inner), Node::Arithm(_));
        }
        false
    }

    fn arithm(&mut self, tree: &Tree<'a>, id: Id, expr: &'a ArithmExpr) {
        if self.commented.contains(&id) {
            self.loose(tree, id);
        }
        if self.commented.contains(&id) || self.unread.contains(&id) {
            return;
        }
        match expr {
            ArithmExpr::Word(word) => {
                let quoted = matches!(
                    word.parts.first(),
                    Some(WordPart::Single(_) | WordPart::Double(_))
                );
                if let Some(parent) = tree.parent(id)
                    && matches!(tree.node(parent), Node::Command(Command::Let(_)))
                {
                    if quoted {
                        self.quoted_sum(tree, word);
                        return;
                    }
                    if loose_sum(expr) {
                        self.loose(tree, id);
                        return;
                    }
                }
                if let [WordPart::Lit(lit)] = word.parts.as_slice()
                    && is_name(&lit.value)
                    && !plain_target(tree, id)
                    && !self.is_index(tree, id)
                    && !in_index(tree, id)
                {
                    let safe = tree.ancestors(id).any(|id| {
                        matches!(tree.node(id), Node::Part(WordPart::Param(param)) if !param.naked_index())
                    });
                    let holder = tree
                        .ancestors(id)
                        .find(|id| matches!(tree.node(*id), Node::Part(_)));
                    let span = match holder.map(|id| (id, tree.node(id))) {
                        Some((id, Node::Part(WordPart::Param(param)))) if !param.short => {
                            let (start, stop) = tree.span(id);
                            (start + 2, stop - 1)
                        }
                        _ => tree.span(id),
                    };
                    self.read(&lit.value, span, safe);
                }
            }
            ArithmExpr::Binary(expr) if is_assign_op(expr.op) => {
                if let Some(name) = target(&expr.x) {
                    let after = expr.x.end().offset() as usize;
                    let gap = tree
                        .src
                        .get(after..)
                        .and_then(|rest| rest.find(expr.op.text()))
                        .unwrap_or_default();
                    let start = after + gap;
                    if expr.op != Token::Assgn {
                        self.read(name, (expr.x.pos().offset() as usize, after), false);
                    }
                    self.assign(name, (start, start + expr.op.text().len()));
                }
            }
            ArithmExpr::Unary(expr) if matches!(expr.op, Token::AddAdd | Token::SubSub) => {
                if let Some(name) = target(&expr.x) {
                    let span = (
                        expr.x.pos().offset() as usize,
                        expr.x.end().offset() as usize,
                    );
                    self.read(name, span, false);
                    self.assign(name, span);
                }
            }
            _ => {}
        }
    }

    fn loose(&mut self, tree: &Tree<'a>, id: Id) {
        if let Some(name) = loose_name(tree, id) {
            self.assign(name, tree.span(id));
        }
    }

    fn quoted_sum(&mut self, tree: &Tree<'a>, word: &'a Word) {
        let start = word.pos().offset() as usize;
        let end = word.end().offset() as usize;
        let gap = if tree.src.get(end..).is_some_and(|rest| {
            let after = gap(rest, 0);
            rest.get(after..).is_some_and(|rest| rest.starts_with('#'))
        }) {
            0
        } else {
            gap(tree.src, end)
        };
        let inner = tree.src.get(start + 1..end - 1).unwrap_or_default();
        if gap > 0 || !reader::is_sum(inner) {
            if let Some(name) = leading_name(inner) {
                self.assign(name, (start, end + gap));
            }
            return;
        }
        for part in &word.parts {
            let mut quote = None;
            let parts = match part {
                WordPart::Double(double) => double.parts.as_slice(),
                part => std::slice::from_ref(part),
            };
            for part in parts {
                match part {
                    WordPart::Lit(lit) => {
                        self.sum_text(lit.pos.offset() as usize, &lit.value, &mut quote);
                    }
                    WordPart::Single(single) => {
                        self.sum_text(start + 1, &single.value, &mut quote);
                    }
                    _ => {}
                }
            }
        }
    }

    fn sum_text(&mut self, start: usize, text: &'a str, quote: &mut Option<char>) {
        let mut from = 0;
        while let Some(rest) = text.get(from..)
            && let Some(first) = rest.chars().next()
        {
            if matches!(first, '\'' | '"' | '`') && quote.is_none_or(|open| open == first) {
                *quote = if quote.is_some() { None } else { Some(first) };
            }
            let size = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            let (name, after) = rest.split_at_checked(size).unwrap_or_default();
            let hidden = quote.is_some()
                || text.get(..from).is_some_and(|text| {
                    let number = text.ends_with('#') && !text.ends_with("${#");
                    number || text.ends_with(['.', '\\']) || text.ends_with("\\$")
                });
            if is_name(name) && !hidden {
                let index = after
                    .starts_with('[')
                    .then(|| after.find(']'))
                    .flatten()
                    .and_then(|at| after.get(at + 1..));
                let trimmed = index.unwrap_or(after).trim_start();
                let at = start + from + size + (after.len() - trimmed.len());
                let op = trimmed.trim_start_matches(['+', '-', '*', '/', '%', '&', '|', '^']);
                let steps = trimmed.starts_with("++")
                    || trimmed.starts_with("--")
                    || text
                        .get(..from)
                        .is_some_and(|before| before.ends_with("++") || before.ends_with("--"));
                let sets = steps || (op.starts_with('=') && !op.starts_with("=="));
                if !sets || steps || op.len() < trimmed.len() {
                    let before = text.get(..from).unwrap_or_default();
                    let (sign, tail) = if before.ends_with("${") {
                        (2, after.find('}').map_or(0, |at| at + 1))
                    } else if before.ends_with('$') {
                        (1, 0)
                    } else {
                        (0, index.map_or(0, |rest| after.len() - rest.len()))
                    };
                    let stop = start + from + size + tail;
                    self.read(name, (start + from - sign, stop), false);
                }
                if sets {
                    let width = trimmed.len() - op.len() + 1;
                    self.assign(name, (at, at + width));
                }
            }
            from += size.max(first.len_utf8());
        }
    }

    fn assignment(&mut self, tree: &Tree<'a>, id: Id, assign: &'a Assign) {
        let Some(name) = assign_name(assign) else {
            return;
        };
        if compares(assign) {
            return;
        }
        let (start, stop) = name_span(tree, id, assign);
        if assign.append {
            self.read(name, (start, stop), false);
        }
        self.assign(name, (start, stop));
        if matches!(name, "PROMPT_COMMAND" | "PS1" | "PS2" | "PS3" | "PS4")
            && let Some(word) = &assign.value
        {
            self.later((start, stop), word);
        }
    }

    fn later(&mut self, span: (usize, usize), word: &'a Word) {
        for name in literals(word).flat_map(names_in) {
            self.read(name, span, false);
        }
    }

    fn guard_word(&mut self, word: &'a Word) {
        let braces = brace_spans(word);
        for part in &word.parts {
            let whole = (part.pos().offset() as usize, part.end().offset() as usize);
            if outside(&braces, whole).is_empty() {
                continue;
            }
            let parts = match part {
                WordPart::Double(double) => double.parts.as_slice(),
                part => std::slice::from_ref(part),
            };
            for part in parts {
                if let WordPart::Param(param) = part
                    && let Some(name) = param_name(param)
                {
                    _ = self.guarded.insert(name.into());
                }
            }
        }
    }

    fn tested_name(&mut self, word: &'a Word, guards: bool) {
        let text = leading_text(word);
        let Some(name) = text
            .split_once('[')
            .map(|(name, _)| name.to_owned())
            .or_else(|| literal(word).map(String::from))
        else {
            return;
        };
        if is_name(&name) {
            if guards {
                _ = self.guarded.insert(name.clone().into());
            }
            let span = (word.pos().offset() as usize, word.end().offset() as usize);
            self.read(name, span, false);
        }
    }

    fn test(&mut self, tree: &Tree<'a>, id: Id, expr: &'a TestExpr) {
        match expr {
            TestExpr::Word(word) => {
                let lone = tree.parent(id).is_some_and(|id| match tree.node(id) {
                    Node::Test(TestExpr::Unary(expr)) => matches!(
                        expr.op,
                        Token::ExclMark | Token::TsEmpStr | Token::TsNempStr
                    ),
                    Node::Test(TestExpr::Binary(expr)) => {
                        matches!(expr.op, Token::AndAnd | Token::OrOr)
                    }
                    _ => true,
                });
                if lone {
                    self.guard_word(word);
                }
            }
            TestExpr::Unary(expr) if matches!(expr.op, Token::TsVarSet | Token::TsRefVar) => {
                if let TestExpr::Word(word) = &expr.x {
                    self.tested_name(word, expr.op == Token::TsVarSet);
                }
            }
            TestExpr::Binary(expr) if compares_numbers(expr.op) => {
                for side in [&expr.x, &expr.y] {
                    if let TestExpr::Word(word) = side
                        && let Some(name) = plain(word)
                    {
                        let name = name.split_once('[').map_or(name, |(name, _)| name);
                        if is_name(name) {
                            let start = word.pos().offset() as usize;
                            self.read(name, (start, word.end().offset() as usize), false);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn command(&mut self, tree: &Tree<'a>, id: Id, cmd: &'a Command) {
        match cmd {
            Command::Call(call) => {
                let words: Vec<(Id, &'a Word)> = tree.words(id).collect();
                if let Some((_, first)) = words.first()
                    && let Some(name) = bare(first)
                    && !call.args.is_empty()
                    && !call.assigns.iter().any(split_name)
                    && (name != "[" || tree.leads(id))
                {
                    self.call(tree, &name, words.get(1..).unwrap_or_default());
                }
            }
            Command::Decl(decl) => self.declare(tree, id, decl),
            Command::For(cmd) => {
                if let Loop::Words(iter) = &cmd.header {
                    let start = cmd.for_pos.offset() as usize;
                    let keyword = if cmd.select { "select" } else { "for" };
                    for name in &iter.names {
                        self.assign(&name.value, (start, start + keyword.len()));
                    }
                }
            }
            Command::Coproc(cmd) => {
                if let Some(name) = cmd.name.as_ref().and_then(plain) {
                    _ = self.guarded.insert(name.into());
                    let inside = std::mem::replace(&mut self.at, tree.parent(id).unwrap_or(id));
                    self.assign(name, coprocess_span(tree, id));
                    self.at = inside;
                }
            }
            _ => {}
        }
    }

    fn declare(&mut self, tree: &Tree<'a>, id: Id, decl: &'a DeclClause) {
        let variant = decl.variant.value.as_str();
        let start = decl.variant.pos.offset() as usize;
        let before = tree.src.get(..start).unwrap_or_default();
        let wrapped = before
            .trim_end_matches([' ', '\t', '\\', '\n'])
            .ends_with("builtin");
        let export = variant == "export" && !wrapped;
        if has_flag(decl, 'f') || has_flag(decl, 'F') {
            return;
        }
        let print = has_flag(decl, 'p') && variant != "local";
        if print && variant == "readonly" {
            return;
        }
        let shown = export || (variant != "readonly" && !wrapped && has_flag(decl, 'x'));
        for child in tree.children(id).skip(decl.assigns.len()) {
            let Node::Assign(arg) = tree.node(child) else {
                continue;
            };
            let span = tree.span(child);
            if arg.name.is_none() {
                if let Some(word) = &arg.value
                    && let Some(name) = plain(word)
                    && let Some(head) = leading_name(name)
                {
                    let rest = name.get(head.len()..).unwrap_or_default();
                    if rest.is_empty() {
                        self.assign(name, span);
                    } else if export
                        && matches!(word.parts.as_slice(), [WordPart::Lit(_)])
                        && !rest.starts_with(['+', '@', '*', '?', '!', '[', '=', '{', '}'])
                    {
                        _ = self.named.insert(head);
                    }
                }
                continue;
            }
            if variant == "nameref" || (arg.naked && arg.index.is_some()) {
                continue;
            }
            let Some(name) = assign_name(arg) else {
                continue;
            };
            if arg.naked && export {
                _ = self.guarded.insert(name.into());
            }
            if print || (arg.naked && export) {
                self.read(name, span, false);
                continue;
            }
            self.assignment(tree, child, arg);
            if arg.naked
                && let Some(used) = self.assigned.last_mut()
            {
                used.safe = true;
            }
            if shown && !compares(arg) {
                self.read(name, span, false);
            }
        }
    }

    fn declared_words(&mut self, tree: &Tree<'a>, name: &str, args: &[(Id, &'a Word)]) {
        let unset: &[char] = match name {
            "local" => &[],
            "export" => &['f', 'F'],
            _ => &['f', 'F', 'p'],
        };
        let print = args.iter().any(|(_, word)| {
            plain(word)
                .and_then(|flags| flags.strip_prefix('-'))
                .is_some_and(|flags| flags.contains(unset))
        });
        for (id, word) in args.iter().filter(|_| !print) {
            self.declared_word(tree.span(*id).0, word);
        }
    }

    fn declared_word(&mut self, start: usize, word: &'a Word) {
        let Some(WordPart::Lit(first)) = word.parts.first() else {
            return;
        };
        let text = first.value.as_str();
        let Some(name) = leading_name(text) else {
            return;
        };
        let rest = text.get(name.len()..).unwrap_or_default();
        let after = rest
            .strip_prefix('[')
            .and_then(|rest| rest.split_once(']'))
            .map_or(rest, |(_, after)| after);
        let span = (start, start + text.len() - after.len());
        if after.starts_with("+=") {
            self.read(name, span, false);
        }
        let alone = after.is_empty() && word.parts.len() == 1;
        if alone || after.starts_with('=') || after.starts_with("+=") {
            self.assign(name, span);
        }
    }

    fn call(&mut self, tree: &Tree<'a>, name: &str, args: &[(Id, &'a Word)]) {
        match name {
            "builtin" => {
                if let Some(((_, first), args)) = args.split_first()
                    && let Some(name) = literal(first)
                    && !matches!(name.as_ref(), "trap" | "alias")
                {
                    if name == "export" {
                        self.declared_words(tree, &name, args);
                    } else {
                        self.call(tree, &name, args);
                    }
                }
            }
            "command" => {
                if let Some(((_, first), args)) = args.split_first()
                    && plain(first) == Some("set")
                {
                    self.call(tree, "set", args);
                }
            }
            "export" => {
                for (id, word) in args {
                    if let Some(name) = bare(word).filter(|name| is_name(name)) {
                        _ = self.guarded.insert(name.clone().into());
                        self.read(name, tree.span(*id), false);
                    } else {
                        self.declared_word(tree.span(*id).0, word);
                        if let Some(WordPart::Lit(lit)) = word.parts.first() {
                            self.named.extend(leading_name(&lit.value));
                        }
                    }
                }
            }
            "declare" | "typeset" | "local" | "readonly" => self.declared_words(tree, name, args),
            "[" => self.bracket(args),
            "read" => self.read_command(tree, args),
            "mapfile" | "readarray" => {
                if let Some((id, word)) = operands(args, "dnOsuCc").next()
                    && let Some(name) = plain(word).filter(|name| is_name(name))
                {
                    self.assign(name, tree.span(id));
                }
            }
            "compgen" => {
                if let Some((id, name)) = generated(args) {
                    self.assign(name.to_owned(), tree.span(id));
                }
            }
            "getopts" => {
                if let Some((id, word)) = args.get(1)
                    && let Some(name) = plain(word).filter(|name| is_name(name))
                {
                    self.assign(name, tree.span(*id));
                }
            }
            "printf" => self.printed(tree, args),
            "wait" => {
                let flag = args.iter().position(|(_, word)| {
                    plain(word)
                        .and_then(|flag| flag.strip_prefix('-')?.strip_suffix('p'))
                        .is_some_and(|flags| flags.bytes().all(|flag| matches!(flag, b'f' | b'n')))
                });
                if let Some((id, word)) = flag.and_then(|at| args.get(at + 1))
                    && let Some(name) = plain(word).filter(|name| is_name(name))
                {
                    self.assign(name, tree.span(*id));
                }
            }
            "run" => {
                let split = args.iter().map_while(|(_, word)| plain(word));
                let split = split
                    .take_while(|flag| flag.starts_with('-'))
                    .any(|flag| flag == "--separate-stderr");
                let names = if split { TEST_RESULTS } else { RUN_RESULTS };
                self.provide(names, tree.command(self.at));
            }
            "set" => {
                let words = args
                    .iter()
                    .map(|(_, word)| literals(word).collect::<String>());
                let words: Vec<_> = words.take_while(|word| word != "--").collect();
                let flag = |flag: char| {
                    let mut flags = words.iter().filter_map(|word| word.strip_prefix('-'));
                    flags.any(|word| !word.starts_with('-') && word.contains(flag))
                };
                self.exports |=
                    flag('a') || (flag('o') && words.iter().any(|word| word == "allexport"));
            }
            "trap" => {
                if let Some((id, word)) = args.first() {
                    self.later(tree.span(*id), word);
                }
            }
            "alias" => {
                for (id, word) in args {
                    self.later(tree.span(*id), word);
                }
            }
            _ if name.starts_with("DEFINE_") => {
                if let Some((id, word)) = args.first()
                    && let Some(name) = plain(word).filter(|name| is_name(name))
                {
                    self.assign(format!("FLAGS_{name}"), tree.span(*id));
                }
            }
            _ => {}
        }
    }

    fn printed(&mut self, tree: &Tree<'a>, args: &[(Id, &'a Word)]) {
        let [(_, flag), (id, word), ..] = args else {
            return;
        };
        if plain(flag) != Some("-v") {
            return;
        }
        let text = leading_text(word);
        let element = text.split_once('[').map(|(name, _)| name);
        if let Some(name) = plain(word).filter(|name| is_name(name)) {
            self.assign(name, tree.span(*id));
        } else if let Some(name) = element
            && is_name(name)
            && bare(word).is_none()
        {
            self.assign(name.to_owned(), tree.span(*id));
        }
    }

    fn bracket(&mut self, args: &[(Id, &'a Word)]) {
        let mut before = Some("[");
        let mut flagged = false;
        for (at, (_, word)) in args.iter().enumerate() {
            let after = args.get(at + 1).and_then(|(_, word)| joint(word));
            let opens = !flagged
                && matches!(
                    before,
                    Some("[" | "!" | "-a" | "-o" | "&&" | "||" | "(" | "\\(")
                );
            if matches!(
                after,
                None | Some("]" | "]]" | "-a" | "-o" | "&&" | "||" | ")" | "\\)")
            ) {
                if matches!(before, Some("-v" | "-R")) {
                    self.tested_name(word, before == Some("-v"));
                } else if opens || matches!(before, Some("-n" | "-z")) {
                    self.guard_word(word);
                }
            }
            let operand = match plain(word) {
                Some("\\)") => true,
                Some("!") => before == Some("!"),
                Some("-n" | "-z" | "-v" | "-R") => !opens,
                _ => false,
            };
            before = joint(word).filter(|_| !operand);
            flagged = opens && matches!(plain(word), Some("-a" | "-o"));
        }
    }

    fn read_command(&mut self, tree: &Tree<'a>, args: &[(Id, &'a Word)]) {
        for (target, name, _) in read_names(args.iter().map(|(_, word)| *word)) {
            if let Some((id, _)) = args.iter().find(|(_, word)| std::ptr::eq(*word, target))
                && is_name(name)
            {
                self.assign(name, tree.span(*id));
            }
        }
    }
}

fn joint(word: &Word) -> Option<&str> {
    let text = plain(word)?;
    let grouped = matches!(text, "\\(" | "\\)") || text.chars().eq([MASK]);
    Some(if grouped { "-a" } else { text })
}

fn is_target(tree: &Tree<'_>, id: Id) -> bool {
    let word = tree.parent(id).and_then(|id| tree.parent(id));
    word.is_some_and(|id| plain_target(tree, id))
}

fn plain_target(tree: &Tree<'_>, id: Id) -> bool {
    let Some(parent) = tree.parent(id) else {
        return false;
    };
    match tree.node(parent) {
        Node::Arithm(ArithmExpr::Binary(expr)) => expr.op == Token::Assgn && id == parent + 1,
        _ => false,
    }
}

fn operands<'a, 'w>(
    args: &'w [(Id, &'a Word)],
    valued: &'w str,
) -> impl Iterator<Item = (Id, &'a Word)> + 'w {
    let mut skip = false;
    args.iter()
        .copied()
        .filter(move |(_, word)| {
            if std::mem::take(&mut skip) {
                return false;
            }
            let Some(flag) = plain(word).and_then(|word| word.strip_prefix('-')) else {
                return !matches!(word.parts.first(), Some(WordPart::Lit(lit)) if lit.value.starts_with('-'));
            };
            skip = flag.find(|c| valued.contains(c)) == flag.len().checked_sub(1) && !flag.is_empty();
            false
        })
}
