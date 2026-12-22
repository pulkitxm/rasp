use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use super::super::flow::{func_names, is_assign_op, plain};
use super::super::tree::{Id, Tree};
use super::super::words::{assign_name, literal};
use super::commands::Cmd;
use crate::ast::{ArithmExpr, Assign, Command, Loop, Word, WordPart};
use crate::token::Token;
use crate::walk::Node;

const READS: &[&str] = &["mapfile", "read", "readarray", "unset"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Blanks {
    Empty,
    None,
    Some,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Number {
    Empty,
    Text,
    Literal,
    Computed,
    Either,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Value {
    blanks: Blanks,
    number: Number,
    text: Option<u64>,
    unset: bool,
    array: bool,
    integer: bool,
}

const fn value(blanks: Blanks, number: Number) -> Value {
    Value {
        blanks,
        number,
        text: None,
        unset: false,
        array: false,
        integer: false,
    }
}

const EMPTY: Value = value(Blanks::Empty, Number::Empty);
const UNKNOWN: Value = value(Blanks::Some, Number::Text);
const COMPUTED: Value = value(Blanks::None, Number::Computed);

fn of(word: Option<&Word>) -> Value {
    let Some(word) = word else {
        return EMPTY;
    };
    let Some(text) = literal(word) else {
        return UNKNOWN;
    };
    let mut found = if text.is_empty() {
        EMPTY
    } else if text.bytes().all(|byte| byte.is_ascii_digit()) {
        value(Blanks::None, Number::Literal)
    } else if text.contains(|c: char| c.is_whitespace() || "*?[".contains(c)) {
        UNKNOWN
    } else {
        value(Blanks::None, Number::Text)
    };
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    found.text = Some(hasher.finish());
    found
}

fn join(x: Value, y: Value) -> Value {
    let blanks = if x.blanks == y.blanks {
        x.blanks
    } else {
        Blanks::Some
    };
    let number = match (x.number, y.number) {
        (x, y) if x == y => x,
        (Number::Literal, Number::Computed) | (Number::Computed, Number::Literal) => {
            Number::Computed
        }
        (Number::Empty, Number::Text) | (Number::Text, Number::Empty) => Number::Text,
        _ => Number::Either,
    };
    Value {
        blanks,
        number,
        text: x.text.filter(|_| x.text == y.text),
        unset: x.unset || y.unset,
        array: x.array || y.array,
        integer: x.integer || y.integer,
    }
}

type Bodies<'a> = HashMap<&'a str, Vec<Id>>;

struct Walk<'t, 'a> {
    tree: &'t Tree<'a>,
    bodies: &'t Bodies<'a>,
    entered: HashSet<Id>,
    values: HashMap<String, Value>,
}

pub(super) fn changes(tree: &Tree<'_>, bodies: &Bodies<'_>, repeated: Id) -> bool {
    let mut found = Walk {
        tree,
        bodies,
        entered: HashSet::new(),
        values: HashMap::new(),
    };
    let scope = tree
        .ancestors(repeated)
        .find(|id| matches!(tree.node(*id), Node::Command(Command::Func(_))));
    if let Some(scope) = scope {
        found.gather(0..scope, false);
        found.gather(scope + 1..repeated, false);
    } else {
        found.gather(0..repeated, false);
    }
    let before = found.values.clone();
    found.entered.clear();
    found.gather(tree.within(repeated), false);
    let mut own = Walk {
        tree,
        bodies,
        entered: HashSet::new(),
        values: HashMap::new(),
    };
    if let Node::Command(Command::For(cmd)) = tree.node(repeated)
        && let Loop::CStyle(header) = &cmd.header
        && header.init.is_some()
        && let Some(init) = tree
            .children(repeated)
            .find(|id| matches!(tree.node(*id), Node::List("expr")))
    {
        own.gather(tree.within(init), false);
    }
    for name in names(tree, repeated) {
        own.put(Some(name), UNKNOWN, false);
    }
    found
        .values
        .retain(|name, _| !own.values.contains_key(name));
    found.values.iter().any(|(name, after)| {
        before
            .get(name)
            .is_none_or(|old| join(*old, *after) != *old)
    })
}

fn names<'a>(tree: &Tree<'a>, id: Id) -> Vec<&'a str> {
    match tree.node(id) {
        Node::Command(Command::For(cmd)) => match &cmd.header {
            Loop::Words(iter) => iter.names.iter().map(|name| name.value.as_str()).collect(),
            Loop::CStyle(_) => Vec::new(),
        },
        _ => Vec::new(),
    }
}

impl<'a> Walk<'_, 'a> {
    fn gather(&mut self, ids: std::ops::Range<Id>, maybe: bool) {
        let tree = self.tree;
        let mut id = ids.start;
        while id < ids.end {
            let apart = tree.after(id) <= ids.end
                && match tree.node(id) {
                    Node::Stmt(stmt) => stmt.background,
                    Node::Command(Command::Binary(binary)) => {
                        matches!(binary.op, Token::Or | Token::OrAnd)
                    }
                    Node::Command(Command::Func(_) | Command::Subshell(_))
                    | Node::Part(WordPart::Cmd(_) | WordPart::Proc(_)) => true,
                    _ => false,
                };
            if apart {
                if let Node::Command(Command::Func(func)) = tree.node(id) {
                    let mut new = UNKNOWN;
                    new.text = u64::try_from(id).ok();
                    for name in func_names(func) {
                        self.put(Some(&format!("{name}()")), new, maybe);
                    }
                }
                id = tree.after(id);
                continue;
            }
            self.set(id, maybe);
            let branches = matches!(
                tree.node(id),
                Node::Command(
                    Command::If(_) | Command::While(_) | Command::For(_) | Command::Case(_)
                )
            );
            if branches && !maybe && tree.after(id) <= ids.end {
                self.gather(tree.within(id), true);
                id = tree.after(id);
            } else {
                id += 1;
            }
        }
    }

    fn put(&mut self, name: Option<&str>, new: Value, maybe: bool) {
        let Some(name) = name else {
            return;
        };
        let old = self.values.get(name).copied();
        let mut new = new;
        if let Some(old) = old {
            new.array |= old.array;
            new.integer |= old.integer;
        }
        if maybe {
            new = join(old.unwrap_or(EMPTY), new);
        }
        _ = self.values.insert(name.to_owned(), new);
    }

    fn assign(&mut self, id: Id, assign: &Assign, maybe: bool) {
        let Some(above) = self.tree.parent(id) else {
            return;
        };
        let name = assign_name(assign);
        let old = name.and_then(|name| self.values.get(name)).copied();
        let mut new = of(assign.value.as_ref());
        if assign.index.is_some() || assign.array.is_some() {
            new = UNKNOWN;
        } else if assign.append
            && old.is_some_and(|old| old.integer || old.number == Number::Computed)
        {
            new = COMPUTED;
        } else if assign.append {
            new = UNKNOWN;
        }
        match self.tree.node(above) {
            Node::Command(Command::Call(call)) if call.args.is_empty() => {}
            Node::Command(Command::Decl(cmd)) => {
                if assign.naked {
                    if cmd.variant.value == "export" {
                        return;
                    }
                    new = old.unwrap_or(UNKNOWN);
                }
                for id in self.tree.children(above) {
                    if let Node::Assign(assign) = self.tree.node(id)
                        && assign.naked
                        && let Some(flag) = assign.value.as_ref().and_then(plain)
                        && flag.starts_with('-')
                    {
                        new.array |= flag.contains(['a', 'A']);
                        new.integer |= flag.contains('i');
                    }
                }
            }
            _ => return,
        }
        self.put(name, new, maybe);
    }

    fn set(&mut self, id: Id, maybe: bool) {
        let tree = self.tree;
        match tree.node(id) {
            Node::Assign(assign) => self.assign(id, assign, maybe),
            Node::Command(Command::For(_)) => {
                for name in names(tree, id) {
                    self.put(Some(name), UNKNOWN, maybe);
                }
            }
            Node::Arithm(ArithmExpr::Binary(expr)) if is_assign_op(expr.op) => {
                if let ArithmExpr::Word(word) = &expr.x {
                    self.put(plain(word), COMPUTED, maybe);
                }
            }
            Node::Arithm(ArithmExpr::Unary(expr)) => {
                if let (Token::AddAdd | Token::SubSub, ArithmExpr::Word(word)) = (expr.op, &expr.x)
                {
                    self.put(plain(word), COMPUTED, maybe);
                }
            }
            Node::Command(Command::Call(_)) => self.call(id, maybe),
            _ => {}
        }
    }

    fn locals(&self, body: Id) -> Vec<&'a str> {
        self.tree
            .within(body)
            .filter(|id| {
                matches!(
                    self.tree.node(*id),
                    Node::Command(Command::Decl(cmd))
                        if matches!(cmd.variant.value.as_str(), "local" | "declare" | "typeset")
                )
            })
            .flat_map(|id| self.tree.children(id))
            .filter_map(|id| match self.tree.node(id) {
                Node::Assign(assign) => assign_name(assign),
                _ => None,
            })
            .collect()
    }

    fn call(&mut self, id: Id, maybe: bool) {
        let cmd = Cmd::new(self.tree, id);
        let Some(name) = cmd.name.as_deref() else {
            return;
        };
        if READS.contains(&name) {
            let mut new = UNKNOWN;
            if name == "unset" {
                new = EMPTY;
                new.unset = true;
            }
            for (_, word) in cmd.args() {
                self.put(plain(word), new, maybe);
            }
            return;
        }
        if name == "printf" {
            let mut words = cmd.args().iter().map(|(_, word)| plain(word));
            if words.next().flatten() == Some("-v") {
                self.put(words.next().flatten(), UNKNOWN, maybe);
            }
            return;
        }
        if name == "wait" {
            let mut words = cmd.args().iter().map(|(_, word)| plain(word));
            if words.any(|word| word == Some("-p")) {
                self.put(words.next().flatten(), UNKNOWN, maybe);
            }
            return;
        }
        let inside = self
            .tree
            .ancestors(id)
            .any(|id| matches!(self.tree.node(id), Node::Command(Command::Func(_))));
        let body = self.bodies.get(name).and_then(|bodies| {
            let before = bodies.iter().rev().find(|body| **body < id);
            before.or_else(|| bodies.first().filter(|_| inside))
        });
        if let Some(body) = body.copied()
            && self.entered.insert(body)
        {
            let before: Vec<_> = self
                .locals(body)
                .into_iter()
                .map(|name| (name, self.values.get(name).copied()))
                .collect();
            self.gather(self.tree.within(body), maybe);
            for (name, old) in before {
                match old {
                    Some(old) => _ = self.values.insert(name.to_owned(), old),
                    None => _ = self.values.remove(name),
                }
            }
        }
    }
}
