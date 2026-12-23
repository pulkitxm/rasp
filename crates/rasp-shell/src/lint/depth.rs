use std::collections::{HashMap, HashSet};

use super::Lint;
use super::checks::{keyed_arrays, operand_depths};
use super::directive::Directives;
use super::sourced::Library;
use super::tree::{Id, Tree};
use super::words::literal;
use crate::ast::{ArithmExpr, CallExpr, Command, DblQuoted, Stmt, TestExpr, Word, WordPart};
use crate::parser::{self, Lang};
use crate::token::Token;
use crate::walk::Node;

const OPTIONS: usize = 16;
const TOP: usize = 2;
const SOURCE: usize = 5;
const APART: usize = 4;

#[derive(Clone, Copy, Default)]
struct Level {
    depth: usize,
    flat: bool,
}

pub(super) struct Depths(Vec<Level>);

struct Builder<'t, 'a> {
    tree: &'t Tree<'a>,
    directives: &'t Directives,
    keyed: HashSet<String>,
    levels: Vec<Level>,
    extra: Vec<usize>,
    placed: HashMap<Id, usize>,
}

impl Depths {
    pub(super) fn new(tree: &Tree<'_>, directives: &Directives) -> Self {
        let mut builder = Builder {
            tree,
            directives,
            keyed: keyed_arrays(tree),
            levels: Vec::with_capacity(tree.len()),
            extra: vec![0; tree.len()],
            placed: HashMap::new(),
        };
        for (id, depth) in operand_depths(tree) {
            if let Some(extra) = builder.extra.get_mut(id) {
                *extra = depth;
            }
        }
        for id in 0..tree.len() {
            let mut level = builder.level(id);
            if let Some(depth) = builder.placed.get(&id) {
                level.depth = *depth;
            }
            builder.levels.push(level);
            if matches!(tree.node(id), Node::Command(Command::Let(_))) {
                builder.quoted_sums(id, level.depth);
            }
            if let Node::Word(word) = tree.node(id) {
                builder.braces(id, word);
            }
            if let Node::Test(TestExpr::Binary(test)) = tree.node(id)
                && test.op == Token::TsReMatch
                && let TestExpr::Word(word) = &test.y
            {
                builder.groups(tree.after(id + 1) + 2, word);
            }
        }
        Self(builder.levels)
    }

    pub(super) fn of(&self, id: Id) -> usize {
        self.0.get(id).copied().unwrap_or_default().depth
    }
}

impl Lint<'_, '_> {
    pub(super) fn mark(&self, id: Id) -> usize {
        let joined = matches!(self.tree.node(id), Node::Stmt(stmt)
            if operator(stmt.cmd.as_ref()).is_some());
        self.depth(id) - if joined { 0 } else { 2 }
    }

    pub(super) fn first_mark(&self, id: Id) -> usize {
        let text = self.tree.text(self.tree.span(id));
        self.mark(id) - negations(text).saturating_sub(1)
    }
}

fn negations(text: &str) -> usize {
    let signs = text.chars().take_while(|c| matches!(c, '!' | ' ' | '\t'));
    signs.filter(|c| *c == '!').count()
}

pub(super) fn in_brackets(tree: &Tree<'_>, id: Id) -> bool {
    let Some(Node::Stmt(Stmt {
        cmd: Some(Command::Call(call)),
        ..
    })) = tree.parent(id).map(|id| tree.node(id))
    else {
        return false;
    };
    let (Some(first), Some(last)) = (call.args.first(), call.args.last()) else {
        return false;
    };
    let start = tree.span(id).0;
    literal(first).as_deref() == Some("[")
        && (first.pos().offset() as usize) < start
        && start < last.pos().offset() as usize
}

impl Builder<'_, '_> {
    fn level(&self, id: Id) -> Level {
        let Some(parent) = self.tree.parent(id) else {
            return Level {
                depth: TOP,
                flat: false,
            };
        };
        let above = self.levels.get(parent).copied().unwrap_or_default();
        let around = self.tree.node(parent);
        let flat = match around {
            Node::Part(WordPart::Param(param)) => !param.naked_index(),
            Node::Arithm(_) | Node::List("offset" | "length") => above.flat,
            Node::Command(Command::Let(_)) => {
                !matches!(self.tree.node(id), Node::Arithm(expr) if is_sum(expr))
            }
            _ => false,
        } || self.is_key(id, parent);
        let step = match self.tree.node(id) {
            Node::Stmt(stmt) => return self.statement(id, stmt, parent, above.depth),
            Node::Arithm(_) => arithmetic(around, self.tree.node(id), flat),
            Node::Word(_) => word(around),
            Node::Part(WordPart::Param(param)) if param.naked_index() => 0,
            Node::Elem(elem) => usize::from(elem.index.is_some()),
            Node::Command(Command::Call(call)) if times(call) => 4,
            Node::Redirect(_) if self.is_body(parent) || in_brackets(self.tree, id) => 0,
            Node::Assign(_) if matches!(around, Node::Command(Command::Decl(cmd)) if cmd.variant.value == "nameref") => {
                0
            }
            Node::Part(_) if matches!(around, Node::Part(WordPart::Glob(_))) => 2,
            Node::Command(_)
            | Node::Redirect(_)
            | Node::Heredoc(_)
            | Node::Part(_)
            | Node::Assign(_)
            | Node::Array(_) => 1,
            Node::List(_) | Node::Lit(_) | Node::Comment(_) | Node::Test(_) | Node::CaseItem(_) => {
                0
            }
        };
        let extra = self.extra.get(id).copied().unwrap_or_default();
        Level {
            depth: above.depth + step + extra - if self.times_option(id, parent) { 3 } else { 0 },
            flat,
        }
    }

    fn is_key(&self, id: Id, parent: Id) -> bool {
        if self.keyed.is_empty() || !matches!(self.tree.node(id), Node::Arithm(_)) {
            return false;
        }
        let name = match self.tree.node(parent) {
            Node::Assign(assign) => assign.name.as_ref(),
            Node::Part(WordPart::Param(param)) if param.naked_index() => param.param.as_ref(),
            Node::Elem(_) => {
                let assign = self.tree.parent(parent).and_then(|id| self.tree.parent(id));
                match assign.map(|id| self.tree.node(id)) {
                    Some(Node::Assign(assign)) => assign.name.as_ref(),
                    _ => None,
                }
            }
            _ => None,
        };
        name.is_some_and(|name| self.keyed.contains(&name.value))
    }

    fn times_option(&self, id: Id, call: Id) -> bool {
        let tree = self.tree;
        if matches!(tree.node(id), Node::Assign(_)) {
            return matches!(tree.node(call), Node::Command(Command::Call(call)) if times(call));
        }
        let dashed = |id: Id| {
            matches!(tree.node(id), Node::Word(_)) && tree.text(tree.span(id)).starts_with('-')
        };
        if !dashed(id) {
            return false;
        }
        let timed = tree
            .parent(call)
            .and_then(|stmt| tree.parent(stmt))
            .is_some_and(|id| matches!(tree.node(id), Node::Command(Command::Time(_))));
        timed
            && matches!(tree.node(call), Node::Command(Command::Call(_)))
            && tree
                .children(call)
                .take(OPTIONS)
                .take_while(|child| dashed(*child))
                .any(|child| child == id)
    }

    fn is_body(&self, id: Id) -> bool {
        self.tree.parent(id).is_some_and(|id| {
            matches!(
                self.tree.node(id),
                Node::Command(Command::Func(_) | Command::TestDecl(_))
            )
        })
    }

    fn statement(&self, id: Id, stmt: &Stmt, parent: Id, above: usize) -> Level {
        let first = id == parent + 1;
        let around = self.tree.node(parent);
        let mut depth = above + usize::from(stmt.background);
        if stmt.negated {
            depth += negations(self.tree.text(self.tree.span(id)));
        }
        let nested = matches!(around, Node::Command(Command::Binary(_))) && first;
        if !nested && self.directives.annotates(self.tree.span(id).0) {
            depth += 1;
        }
        if let Some(Command::Call(call)) = &stmt.cmd
            && call
                .args
                .iter()
                .take(SOURCE)
                .any(|word| self.directives.resolves(word.pos().offset() as usize))
        {
            depth += 1;
        }
        let own = operator(stmt.cmd.as_ref());
        depth += match around {
            Node::Command(Command::Func(_) | Command::TestDecl(_)) => 0,
            Node::Command(Command::Coproc(_)) => 1,
            Node::Command(Command::Binary(binary)) if is_pipe(binary.op) => {
                let depth = if own.is_some_and(is_pipe) {
                    depth - 1
                } else {
                    depth + 1
                };
                return Level { depth, flat: false };
            }
            _ if own.is_some() => 0,
            _ => 2,
        };
        Level { depth, flat: false }
    }

    fn quoted_sums(&mut self, id: Id, above: usize) {
        let tree = self.tree;
        let rest = tree.src.get(tree.span(id).1..).unwrap_or_default();
        let ahead = rest.trim_start_matches([' ', '\t']);
        let apart = ahead.len() < rest.len();
        let flat = if ahead.starts_with('#') {
            APART - 1
        } else {
            APART
        };
        for sum in tree.children(id) {
            let Some((word, parts)) = tree.words(sum).next() else {
                continue;
            };
            let [WordPart::Double(DblQuoted { dollar: false, .. })] = parts.parts.as_slice() else {
                continue;
            };
            let (start, stop) = tree.span(word);
            let text = tree.text((start + 1, stop - 1));
            if !text.contains('$') {
                continue;
            }
            let Some(depths) = inside(text) else {
                continue;
            };
            for id in tree.within(word) {
                if matches!(tree.node(id), Node::Part(_))
                    && let Some(depth) = depths.get(&(tree.span(id).0 - start))
                    && !matches!(tree.node(id), Node::Part(WordPart::Double(_)))
                {
                    let depth = if apart { flat } else { *depth };
                    _ = self.placed.insert(id, above + depth);
                }
            }
        }
    }

    fn groups(&mut self, from: Id, word: &Word) {
        let mut open = 0_usize;
        let mut id = from;
        for part in &word.parts {
            if let WordPart::Lit(lit) = part {
                let mut escaped = false;
                for c in lit.value.chars() {
                    match c {
                        '(' if !escaped => open += 1,
                        ')' if !escaped => open = open.saturating_sub(1),
                        _ => {}
                    }
                    escaped = c == '\\' && !escaped;
                }
            } else if let Some(extra) = self.extra.get_mut(id) {
                *extra += open;
            }
            id = self.tree.after(id);
        }
    }

    fn braces(&mut self, id: Id, word: &Word) {
        if !word
            .parts
            .iter()
            .any(|part| matches!(part, WordPart::Lit(lit) if lit.value.contains('{')))
        {
            return;
        }
        let parts: Vec<Id> = self.tree.children(id).collect();
        for (from, to) in expansions(word) {
            for id in parts.get(from + 1..to).unwrap_or_default() {
                if let Some(extra) = self.extra.get_mut(*id) {
                    *extra += 2;
                }
            }
        }
    }
}

fn inside(text: &str) -> Option<HashMap<usize, usize>> {
    let text = format!("(({text}))");
    let modes = (false, false);
    let file = parser::parse_plain((&text, 0), Lang::Bash, parser::MAX_NESTING, &[], modes).ok()?;
    let library = Library::default();
    let tree = Tree::new(&text, &file, &library);
    let depths = Depths::new(&tree, &Directives::default());
    let base = (0..tree.len()).find(|id| matches!(tree.node(*id), Node::Command(_)))?;
    let base = depths.of(base);
    let mut found = HashMap::new();
    for id in 0..tree.len() {
        if matches!(tree.node(id), Node::Part(_)) {
            let at = tree.span(id).0 - 1;
            _ = found.entry(at).or_insert_with(|| depths.of(id) - base);
        }
    }
    Some(found)
}

const fn operator(cmd: Option<&Command>) -> Option<Token> {
    match cmd {
        Some(Command::Binary(binary)) => Some(binary.op),
        _ => None,
    }
}

const fn is_pipe(op: Token) -> bool {
    matches!(op, Token::Or | Token::OrAnd)
}

fn times(call: &CallExpr) -> bool {
    match call.args.as_slice() {
        [first, next, ..] if literal(first).as_deref() == Some("time") => {
            literal(next).is_some()
                || !matches!(next.parts.first(), Some(WordPart::Lit(lit)) if lit.value.starts_with('-'))
        }
        _ => false,
    }
}

fn is_sum(expr: &ArithmExpr) -> bool {
    match expr {
        ArithmExpr::Word(word) => {
            word.parts.len() < 2
                || !word
                    .parts
                    .iter()
                    .any(|part| matches!(part, WordPart::Lit(_)))
        }
        ArithmExpr::Binary(expr) => is_sum(&expr.x) && is_sum(&expr.y),
        ArithmExpr::Unary(expr) => is_sum(&expr.x),
        ArithmExpr::Paren(expr) => is_sum(&expr.x),
        ArithmExpr::Flags(_) | ArithmExpr::Call(_) => true,
    }
}

const fn word(around: Node<'_>) -> usize {
    match around {
        Node::Redirect(_) => 2,
        Node::Assign(assign) if assign.naked => 0,
        Node::Arithm(_) | Node::Test(_) => 0,
        _ => 1,
    }
}

fn arithmetic(around: Node<'_>, own: Node<'_>, flat: bool) -> usize {
    match around {
        Node::Part(WordPart::Param(_))
        | Node::List(_)
        | Node::Command(_)
        | Node::Assign(_)
        | Node::Elem(_)
            if flat =>
        {
            1
        }
        _ if flat => 0,
        Node::Arithm(ArithmExpr::Binary(binary)) => usize::from(
            binary.op != Token::Comma
                && !matches!(own, Node::Arithm(ArithmExpr::Binary(inner))
                    if binary.op == Token::Quest && inner.op == Token::Colon),
        ),
        Node::Arithm(ArithmExpr::Paren(_)) => 2,
        Node::Arithm(_) => 1,
        _ => 2,
    }
}

fn expansions(word: &Word) -> Vec<(usize, usize)> {
    let mut open: Vec<(usize, bool)> = Vec::new();
    let mut found = Vec::new();
    for (at, part) in word.parts.iter().enumerate() {
        let WordPart::Lit(lit) = part else {
            continue;
        };
        let mut before = ' ';
        for c in lit.value.chars() {
            if before == '\\' {
                before = ' ';
                continue;
            }
            match (c, open.last_mut()) {
                ('{', _) => open.push((at, false)),
                (',', Some(last)) => last.1 = true,
                ('.', Some(last)) if before == '.' => last.1 = true,
                ('}', Some((from, true))) => {
                    found.push((*from, at));
                    _ = open.pop();
                }
                ('}', Some(_)) => _ = open.pop(),
                _ => {}
            }
            before = c;
        }
    }
    found
}
