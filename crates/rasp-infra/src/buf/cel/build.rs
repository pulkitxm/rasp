/*!
Derived from cel-go, changed and rewritten in Rust.
Copyright 2018-2026 Google LLC
Licensed under the Apache License, Version 2.0, see LICENSE-APACHE and NOTICE.
*/

use std::rc::Rc;

use super::antlr::Token;
use super::ast::ACCUMULATOR;
use super::ast::{Constant, Expr, FieldEntry, Fold, Id, Issues, MapEntry, NOWHERE, Node, Places};
use super::token::{BYTES, FALSE, FLOAT, INT, NULL, STRING, TRUE, UINT};
use super::tree::{Child, Entries, Key, Name, Shape, Tree};
use super::unescape::unescape;

const MAX_DEPTH: usize = 250;
const MAX_NODES: usize = 100_000;
const VISIBLE_ACCUMULATOR: &str = "__result__";

const RESERVED: [&str; 21] = [
    "as",
    "break",
    "const",
    "continue",
    "else",
    "false",
    "for",
    "function",
    "if",
    "import",
    "in",
    "let",
    "loop",
    "package",
    "namespace",
    "null",
    "return",
    "true",
    "var",
    "void",
    "while",
];

pub(super) struct TooDeep;

type Built<T> = Result<T, TooDeep>;

#[derive(Debug, Default)]
pub(super) struct Builder {
    pub(super) places: Places,
    pub(super) issues: Issues,
    depth: usize,
}

fn call(id: Id, function: &str, args: Vec<Expr>) -> Expr {
    Expr {
        id,
        node: Node::Call {
            function: function.into(),
            target: None,
            args,
        },
    }
}

fn text_of(token: Option<&Token>) -> &str {
    token.map_or("", |token| &*token.text)
}

fn operator(text: &str) -> Option<&'static str> {
    Some(match text {
        "+" => "_+_",
        "/" => "_/_",
        "==" => "_==_",
        ">" => "_>_",
        ">=" => "_>=_",
        "in" => "@in",
        "<" => "_<_",
        "<=" => "_<=_",
        "%" => "_%_",
        "*" => "_*_",
        "!=" => "_!=_",
        "-" => "_-_",
        _ => return None,
    })
}

fn balanced(function: &str, terms: &mut std::vec::IntoIter<Expr>, ops: &[Id]) -> Option<Expr> {
    let Some(middle) = ops.len().checked_div(2).filter(|_| !ops.is_empty()) else {
        return terms.next();
    };
    let (before, rest) = ops.split_at(middle);
    let (op, after) = rest.split_first()?;
    let left = balanced(function, terms, before)?;
    let right = balanced(function, terms, after)?;
    Some(call(*op, function, vec![left, right]))
}

impl Builder {
    fn unknown(&mut self, at: Option<usize>) -> Expr {
        Expr {
            id: self.places.add(at),
            node: Node::Unknown,
        }
    }

    fn fail(&mut self, at: Option<usize>, message: impl Into<String>) -> Expr {
        let expr = self.unknown(at);
        self.issues.add(at, message);
        expr
    }

    fn token(&mut self, token: Option<&Token>) -> Id {
        token.map_or(NOWHERE, |token| self.places.add(Some(token.at)))
    }

    pub(super) fn visit(&mut self, tree: &Child) -> Built<Expr> {
        let Some(tree) = tree else {
            return Ok(self.unknown(None));
        };
        self.tree(tree)
    }

    pub(super) fn tree(&mut self, tree: &Tree) -> Built<Expr> {
        let deep = matches!(
            tree.shape,
            Shape::Conditional { .. }
                | Shape::Binary { .. }
                | Shape::Select { .. }
                | Shape::MemberCall { .. }
                | Shape::Index { .. }
        );
        if deep {
            self.depth += 1;
            if self.depth > MAX_DEPTH {
                return Err(TooDeep);
            }
        }
        let expr = self.shape(tree)?;
        self.depth -= usize::from(deep);
        Ok(expr)
    }

    fn shape(&mut self, tree: &Tree) -> Built<Expr> {
        let at = Some(tree.at);
        match &tree.shape {
            Shape::Broken => {
                if self.issues.is_empty() {
                    return Ok(self.fail(None, "unknown parse element encountered: <<nil>>"));
                }
                Ok(self.unknown(None))
            }
            Shape::Unary => {
                let id = self.places.add(at);
                Ok(Expr {
                    id,
                    node: Node::Constant(Constant::String("<<error>>".into())),
                })
            }
            Shape::Conditional { op, first, yes, no } => {
                let first = self.visit(first)?;
                let id = self.places.add(Some(op.at));
                let args = vec![first, self.visit(yes)?, self.visit(no)?];
                Ok(call(id, "_?_:_", args))
            }
            Shape::Logic {
                and,
                first,
                ops,
                rest,
            } => self.logic(at, *and, first, ops, rest),
            Shape::Binary { op, left, right } => {
                let Some(function) = operator(text_of(op.as_ref())) else {
                    return Ok(self.fail(at, "operator not found"));
                };
                let left = self.visit(left)?;
                let id = self.token(op.as_ref());
                let right = self.visit(right)?;
                Ok(call(id, function, vec![left, right]))
            }
            Shape::Prefix { not, ops, member } => {
                if ops.len().is_multiple_of(2) {
                    return self.visit(member);
                }
                let id = self.token(ops.first());
                let args = vec![self.visit(member)?];
                Ok(call(id, if *not { "!_" } else { "-_" }, args))
            }
            Shape::Select {
                member,
                op,
                optional,
                name,
            } => {
                let operand = self.visit(member)?;
                Ok(self.select(at, operand, op.as_ref(), optional.is_some(), name.as_ref()))
            }
            Shape::MemberCall {
                member,
                name,
                open,
                args,
            } => {
                let target = self.visit(member)?;
                let Some(name) = name else {
                    return Ok(self.unknown(at));
                };
                let id = self.token(open.as_ref());
                let args = self.all(args)?;
                Ok(self.call_or_macro(id, &name.text, Some(target), args))
            }
            Shape::Index {
                member,
                op,
                optional,
                index,
            } => {
                let target = self.visit(member)?;
                let Some(op) = op else {
                    return Ok(self.unknown(at));
                };
                let id = self.places.add(Some(op.at));
                let index = self.visit(index)?;
                if optional.is_some() {
                    return Ok(self.fail(Some(op.at), "unsupported syntax '[?'"));
                }
                Ok(call(id, "_[_]", vec![target, index]))
            }
            shape => self.primary(at, shape),
        }
    }

    fn primary(&mut self, at: Option<usize>, shape: &Shape) -> Built<Expr> {
        match shape {
            Shape::Ident { dot, name } => {
                let Some(name) = name else {
                    return Ok(self.unknown(at));
                };
                let Some(text) = Self::free_name(dot.as_ref(), name) else {
                    return Ok(self.reserved(at, name));
                };
                let id = self.places.add(Some(name.at));
                Ok(Expr {
                    id,
                    node: Node::Ident(text),
                })
            }
            Shape::Call {
                dot,
                name,
                open,
                args,
            } => {
                let Some(name) = name else {
                    return Ok(self.unknown(at));
                };
                let Some(text) = Self::free_name(dot.as_ref(), name) else {
                    return Ok(self.reserved(at, name));
                };
                let id = self.token(open.as_ref());
                let args = self.all(args)?;
                Ok(self.call_or_macro(id, &text, None, args))
            }
            Shape::List { open, items } => {
                let id = self.token(open.as_ref());
                let mut all = Vec::with_capacity(items.len());
                for item in items {
                    all.push(self.visit(&item.value)?);
                    if let Some(optional) = &item.optional {
                        self.fail(Some(optional.at), "unsupported syntax '?'");
                    }
                }
                Ok(Expr {
                    id,
                    node: Node::List(all),
                })
            }
            Shape::Map { open, entries } => {
                let id = self.token(open.as_ref());
                let entries = self.map_entries(entries)?;
                Ok(Expr {
                    id,
                    node: Node::Map(entries),
                })
            }
            Shape::Message {
                dot,
                names,
                open,
                entries,
            } => {
                let names: Vec<&str> = names.iter().map(|name| &*name.text).collect();
                let dot = if dot.is_some() { "." } else { "" };
                let name = format!("{dot}{}", names.join(".")).into();
                let id = self.token(open.as_ref());
                let fields = self.fields(entries)?;
                Ok(Expr {
                    id,
                    node: Node::Struct { name, fields },
                })
            }
            Shape::Literal { sign, value } => Ok(self.literal(at, sign.as_ref(), value)),
            _ => Ok(self.unknown(None)),
        }
    }

    fn free_name(dot: Option<&Token>, name: &Token) -> Option<Rc<str>> {
        if RESERVED.contains(&&*name.text) {
            return None;
        }
        Some(if dot.is_some() {
            format!(".{}", name.text).into()
        } else {
            name.text.clone()
        })
    }

    fn reserved(&mut self, at: Option<usize>, name: &Token) -> Expr {
        self.fail(at, format!("reserved identifier: {}", name.text))
    }

    fn all(&mut self, children: &[Child]) -> Built<Vec<Expr>> {
        children.iter().map(|child| self.visit(child)).collect()
    }

    fn logic(
        &mut self,
        at: Option<usize>,
        and: bool,
        first: &Child,
        ops: &[Token],
        rest: &[Child],
    ) -> Built<Expr> {
        let mut terms = vec![self.visit(first)?];
        let mut ids = Vec::with_capacity(ops.len());
        for (index, op) in ops.iter().enumerate() {
            let Some(next) = rest.get(index) else {
                let sign = if and { "&&" } else { "||" };
                return Ok(self.fail(at, format!("unexpected character, wanted '{sign}'")));
            };
            terms.push(self.visit(next)?);
            ids.push(self.places.add(Some(op.at)));
        }
        let function = if and { "_&&_" } else { "_||_" };
        let expr = balanced(function, &mut terms.into_iter(), &ids);
        Ok(expr.unwrap_or(Expr {
            id: NOWHERE,
            node: Node::Unknown,
        }))
    }

    fn name(&mut self, at: Option<usize>, name: &Name) -> Option<Rc<str>> {
        match name {
            Name::Simple(token) => Some(token.text.clone()),
            Name::Escaped(token) => {
                let inner = token
                    .text
                    .strip_prefix('`')
                    .and_then(|text| text.strip_suffix('`'));
                let inner = inner.filter(|inner| !inner.is_empty());
                if inner.is_none() {
                    self.fail(at, "invalid escaped identifier: underflow");
                }
                inner.map(Rc::from)
            }
            Name::Unknown => {
                self.fail(at, "unsupported ident kind");
                None
            }
        }
    }

    fn select(
        &mut self,
        at: Option<usize>,
        operand: Expr,
        op: Option<&Token>,
        optional: bool,
        name: Option<&(usize, Name)>,
    ) -> Expr {
        let (Some((start, name)), Some(op)) = (name, op) else {
            return self.unknown(at);
        };
        let field = self.name(Some(*start), name).unwrap_or_default();
        if optional {
            return self.fail(Some(op.at), "unsupported syntax '.?'");
        }
        let id = self.places.add(Some(op.at));
        Expr {
            id,
            node: Node::Select {
                operand: Box::new(operand),
                field,
                test: false,
            },
        }
    }

    fn map_entries(&mut self, entries: &Entries) -> Built<Vec<MapEntry>> {
        let mut all = Vec::with_capacity(entries.colons.len());
        for (index, colon) in entries.colons.iter().enumerate() {
            self.places.add(Some(colon.at));
            let (Some(key), Some(value)) = (entries.keys.get(index), entries.values.get(index))
            else {
                return Ok(Vec::new());
            };
            if key.optional.is_some() {
                self.fail(Some(key.at), "unsupported syntax '?'");
                continue;
            }
            let key = self.visit(&key.value)?;
            let value = self.visit(value)?;
            all.push(MapEntry { key, value });
        }
        Ok(all)
    }

    fn fields(&mut self, entries: &Entries) -> Built<Vec<FieldEntry>> {
        let mut all = Vec::with_capacity(entries.keys.len());
        for (index, key) in entries.keys.iter().enumerate() {
            let (Some(colon), Some(value)) = (entries.colons.get(index), entries.values.get(index))
            else {
                return Ok(Vec::new());
            };
            let id = self.places.add(Some(colon.at));
            let Key { optional: None, .. } = key else {
                self.fail(Some(key.at), "unsupported syntax '?'");
                continue;
            };
            let Some(name) = self.name(Some(entries.at), &key.name) else {
                continue;
            };
            let value = self.visit(value)?;
            all.push(FieldEntry { id, name, value });
        }
        Ok(all)
    }

    fn literal(&mut self, at: Option<usize>, sign: Option<&Token>, value: &Token) -> Expr {
        match self.constant(at, text_of(sign), value) {
            Ok(constant) => Expr {
                id: self.places.add(at),
                node: Node::Constant(constant),
            },
            Err(message) => self.fail(at, message),
        }
    }

    fn constant(
        &mut self,
        at: Option<usize>,
        sign: &str,
        token: &Token,
    ) -> Result<Constant, &'static str> {
        let text = &*token.text;
        match token.kind {
            INT => {
                let (digits, base) = digits(text);
                let value = i64::from_str_radix(&format!("{sign}{digits}"), base);
                value.map(Constant::Int).map_err(|_| "invalid int literal")
            }
            UINT => {
                let (digits, base) = digits(text.strip_suffix(['u', 'U']).unwrap_or_default());
                let value = u64::from_str_radix(digits, base);
                value
                    .map(Constant::Uint)
                    .map_err(|_| "invalid uint literal")
            }
            FLOAT => {
                let value = format!("{sign}{text}")
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite());
                value.map(Constant::Double).ok_or("invalid double literal")
            }
            STRING => {
                let value = self.unquote(at, text, false);
                Ok(Constant::String(String::from_utf8_lossy(&value).into()))
            }
            BYTES => {
                let text = text.strip_prefix(['b', 'B']).unwrap_or_default();
                Ok(Constant::Bytes(self.unquote(at, text, true).into()))
            }
            TRUE => Ok(Constant::Bool(true)),
            FALSE => Ok(Constant::Bool(false)),
            NULL => Ok(Constant::Null),
            _ => Err("invalid literal"),
        }
    }

    fn unquote(&mut self, at: Option<usize>, text: &str, bytes: bool) -> Vec<u8> {
        unescape(text, bytes).unwrap_or_else(|message| {
            self.fail(at, message);
            text.as_bytes().to_vec()
        })
    }

    fn call_or_macro(
        &mut self,
        id: Id,
        function: &str,
        target: Option<Expr>,
        args: Vec<Expr>,
    ) -> Expr {
        let kind = Macro::find(function, target.is_some(), args.len());
        let Some(kind) = kind else {
            let target = target.map(Box::new);
            return Expr {
                id,
                node: Node::Call {
                    function: function.into(),
                    target,
                    args,
                },
            };
        };
        if self.places.count() > MAX_NODES {
            return self.too_many(id, function);
        }
        let mut expander = Expander {
            places: &mut self.places,
            id,
        };
        let result = expander.expand(kind, target, args);
        if self.places.count() > MAX_NODES {
            return self.too_many(id, function);
        }
        match result {
            Ok(expr) => {
                self.places.remove(id);
                expr
            }
            Err((place, message)) => {
                let at = self.places.get(place);
                self.places.remove(id);
                self.fail(at, message)
            }
        }
    }

    fn too_many(&mut self, id: Id, function: &str) -> Expr {
        let at = self.places.get(id);
        self.places.remove(id);
        self.fail(
            at,
            format!(
                "expression count exceeds limit of {MAX_NODES} while expanding macro '{function}'"
            ),
        )
    }
}

fn digits(text: &str) -> (&str, u32) {
    text.strip_prefix("0x")
        .map_or((text, 10), |digits| (digits, 16))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Macro {
    Has,
    All,
    Exists,
    ExistsOne,
    Map,
    Filter,
}

impl Macro {
    fn find(function: &str, member: bool, args: usize) -> Option<Self> {
        Some(match (function, member, args) {
            ("has", false, 1) => Self::Has,
            ("all", true, 2) => Self::All,
            ("exists", true, 2) => Self::Exists,
            ("exists_one", true, 2) => Self::ExistsOne,
            ("map", true, 2 | 3) => Self::Map,
            ("filter", true, 2) => Self::Filter,
            _ => return None,
        })
    }
}

struct Expander<'a> {
    places: &'a mut Places,
    id: Id,
}

type Expanded = Result<Expr, (Id, &'static str)>;

impl Expander<'_> {
    fn make(&mut self, node: Node) -> Expr {
        let at = self.places.get(self.id);
        Expr {
            id: self.places.add(at),
            node,
        }
    }

    fn accumulator(&mut self) -> Expr {
        self.make(Node::Ident(ACCUMULATOR.into()))
    }

    fn constant(&mut self, constant: Constant) -> Expr {
        self.make(Node::Constant(constant))
    }

    fn call(&mut self, function: &str, args: Vec<Expr>) -> Expr {
        self.make(Node::Call {
            function: function.into(),
            target: None,
            args,
        })
    }

    fn expand(&mut self, kind: Macro, target: Option<Expr>, args: Vec<Expr>) -> Expanded {
        let mut args = args.into_iter();
        let missing = (NOWHERE, "missing argument");
        let first = args.next().ok_or(missing)?;
        if kind == Macro::Has {
            let id = first.id;
            let Node::Select { operand, field, .. } = first.node else {
                return Err((id, "invalid argument to has() macro"));
            };
            return Ok(self.make(Node::Select {
                operand,
                field,
                test: true,
            }));
        }
        let Node::Ident(variable) = first.node.clone() else {
            let quantifier = matches!(kind, Macro::All | Macro::Exists | Macro::ExistsOne);
            let message = if quantifier {
                "argument must be a simple name"
            } else {
                "argument is not an identifier"
            };
            return Err((first.id, message));
        };
        if &*variable == ACCUMULATOR || &*variable == VISIBLE_ACCUMULATOR {
            return Err((
                first.id,
                "iteration variable overwrites accumulator variable",
            ));
        }
        let second = args.next().ok_or(missing)?;
        let range = target.ok_or(missing)?;
        let [initial, condition, step, result] = match kind {
            Macro::All => self.all(second),
            Macro::Exists => self.exists(second),
            Macro::ExistsOne => self.exists_one(second),
            Macro::Filter => self.collect(Some(second), first),
            _ => match args.next() {
                Some(third) => self.collect(Some(second), third),
                None => self.collect(None, second),
            },
        };
        let fold = Fold {
            range,
            variable,
            initial,
            condition,
            step,
            result,
        };
        Ok(self.make(Node::Fold(Box::new(fold))))
    }

    fn all(&mut self, body: Expr) -> [Expr; 4] {
        let initial = self.constant(Constant::Bool(true));
        let found = self.accumulator();
        let condition = self.call("@not_strictly_false", vec![found]);
        let found = self.accumulator();
        let step = self.call("_&&_", vec![found, body]);
        [initial, condition, step, self.accumulator()]
    }

    fn exists(&mut self, body: Expr) -> [Expr; 4] {
        let initial = self.constant(Constant::Bool(false));
        let found = self.accumulator();
        let not = self.call("!_", vec![found]);
        let condition = self.call("@not_strictly_false", vec![not]);
        let found = self.accumulator();
        let step = self.call("_||_", vec![found, body]);
        [initial, condition, step, self.accumulator()]
    }

    fn exists_one(&mut self, body: Expr) -> [Expr; 4] {
        let initial = self.constant(Constant::Int(0));
        let condition = self.constant(Constant::Bool(true));
        let args = vec![self.accumulator(), self.constant(Constant::Int(1))];
        let more = self.call("_+_", args);
        let same = self.accumulator();
        let step = self.call("_?_:_", vec![body, more, same]);
        let args = vec![self.accumulator(), self.constant(Constant::Int(1))];
        [initial, condition, step, self.call("_==_", args)]
    }

    fn collect(&mut self, filter: Option<Expr>, item: Expr) -> [Expr; 4] {
        let initial = self.make(Node::List(Vec::new()));
        let condition = self.constant(Constant::Bool(true));
        let found = self.accumulator();
        let item = self.make(Node::List(vec![item]));
        let mut step = self.call("_+_", vec![found, item]);
        if let Some(filter) = filter {
            let same = self.accumulator();
            step = self.call("_?_:_", vec![filter, step, same]);
        }
        [initial, condition, step, self.accumulator()]
    }
}
