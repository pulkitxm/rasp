use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Defs,
        Kind::Send,
        Kind::Block,
        Kind::If,
        Kind::Masgn,
        Kind::OrAsgn,
        Kind::AndAsgn,
        Kind::Args,
        Kind::Blockarg,
        Kind::Resbody,
        Kind::InPattern,
        Kind::Lvasgn,
        Kind::Def,
        Kind::OpAsgn,
        Kind::While,
        Kind::Until,
    ],
    autocorrect: true,
    incompatible: &["Layout/DotPosition"],
    make: |_| Box::new(RedundantSelf::default()),
    ..CopDef::new("Style/RedundantSelf")
};

const KEYWORDS: &[&str] = &[
    "alias",
    "and",
    "begin",
    "break",
    "case",
    "class",
    "def",
    "defined?",
    "do",
    "else",
    "elsif",
    "end",
    "ensure",
    "false",
    "for",
    "if",
    "in",
    "module",
    "next",
    "nil",
    "not",
    "or",
    "redo",
    "rescue",
    "retry",
    "return",
    "self",
    "super",
    "then",
    "true",
    "undef",
    "unless",
    "until",
    "when",
    "while",
    "yield",
    "__FILE__",
    "__LINE__",
    "__ENCODING__",
];

const KERNEL_METHODS: &[&str] = &[
    "__callee__",
    "__dir__",
    "__method__",
    "`",
    "abort",
    "at_exit",
    "autoload",
    "autoload?",
    "binding",
    "block_given?",
    "caller",
    "caller_locations",
    "catch",
    "eval",
    "exec",
    "exit",
    "exit!",
    "fail",
    "fork",
    "format",
    "gets",
    "global_variables",
    "iterator?",
    "lambda",
    "load",
    "local_variables",
    "loop",
    "open",
    "p",
    "print",
    "printf",
    "proc",
    "putc",
    "puts",
    "raise",
    "rand",
    "readline",
    "readlines",
    "require",
    "require_relative",
    "select",
    "set_trace_func",
    "sleep",
    "spawn",
    "sprintf",
    "srand",
    "syscall",
    "system",
    "test",
    "throw",
    "trace_var",
    "trap",
    "untrace_var",
    "warn",
];

#[derive(Default)]
struct RedundantSelf<'a> {
    allowed: FxHashSet<u32>,
    scope_of: FxHashMap<u32, usize>,
    scopes: Vec<Vec<&'a str>>,
}

fn is_multiple_assignment_target(node: Node<'_>) -> bool {
    node.parent()
        .and_then(|parent| {
            if parent.is(Kind::Splat) {
                parent.parent()
            } else {
                Some(parent)
            }
        })
        .is_some_and(|parent| parent.is(Kind::Mlhs))
}

fn is_regular_method_call(node: Node<'_>) -> bool {
    !(node.is_operator_method()
        || node.is_method_in(KEYWORDS)
        || node.is_camel_case_method()
        || node.is_setter_method()
        || node.is_implicit_call())
}

fn is_it_in_block(node: Node<'_>) -> bool {
    node.is_method("it")
        && !node.has_arguments()
        && !node.is_block_literal()
        && node
            .ancestors()
            .find(|ancestor| ancestor.is(Kind::Block))
            .and_then(Node::args_node)
            .is_some_and(|arguments| arguments.expr().is_none())
}

impl<'a> RedundantSelf<'a> {
    fn scope(&mut self, node: Node<'a>) -> usize {
        let next = self.scopes.len();
        let scope = *self.scope_of.entry(node.id()).or_insert(next);
        if scope == next {
            self.scopes.push(Vec::new());
        }
        scope
    }

    fn declare(&mut self, node: Node<'a>, name: Option<&'a str>) {
        if let Some(name) = name {
            let scope = self.scope(node);
            self.scopes[scope].push(name);
        }
    }

    fn share_scope(&mut self, node: Node<'a>, scope: usize) {
        for child in node.descendants() {
            self.scope_of.insert(child.id(), scope);
        }
    }

    fn is_declared(&self, node: Node<'a>, name: &str) -> bool {
        self.scope_of
            .get(&node.id())
            .is_some_and(|&scope| self.scopes[scope].contains(&name))
    }

    fn declare_in_value(&mut self, value: Option<Node<'a>>, name: Option<&'a str>) {
        let Some(value) = value else {
            return;
        };
        if value.is(Kind::Send) && value.has_arguments() {
            for argument in value.arguments() {
                self.declare(argument, name);
            }
        } else {
            self.declare(value, name);
        }
    }

    fn declare_targets(&mut self, value: Option<Node<'a>>, targets: Option<Node<'a>>) {
        for target in targets.into_iter().flat_map(Node::child_nodes) {
            self.declare_in_value(value, target.sym(0));
        }
    }

    fn declare_argument(&mut self, argument: Node<'a>) {
        if argument.is(Kind::Mlhs) {
            self.declare_arguments(argument);
        } else if argument.kind().is_argument() {
            self.declare(argument, argument.sym(0));
        }
    }

    fn declare_arguments(&mut self, arguments: Node<'a>) {
        for argument in arguments.child_nodes() {
            self.declare_argument(argument);
        }
    }

    fn allow_target(&mut self, node: Node<'a>) {
        if let Some(target) = node
            .lhs()
            .filter(|target| target.is(Kind::Send) && target.is_self_receiver())
        {
            self.allowed.insert(target.id());
        }
    }

    fn is_allowed(&self, node: Node<'a>) -> bool {
        let name = node.method_name();
        self.allowed.contains(&node.id())
            || KERNEL_METHODS.contains(&name)
            || self.is_declared(node, name)
            || node
                .ancestors()
                .any(|ancestor| self.is_declared(ancestor, name))
    }

    fn check(&self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(receiver) = node.receiver().filter(|node| node.is(Kind::Self_)) else {
            return;
        };
        if !is_regular_method_call(node)
            || is_multiple_assignment_target(node)
            || self.is_allowed(node)
            || is_it_in_block(node)
        {
            return;
        }
        cx.add(receiver, "Redundant `self` detected.", |fix| {
            fix.remove(receiver);
            match node.loc_dot() {
                Some(dot) => fix.remove(dot),
                None => cx.abort(),
            }
        });
    }
}

impl<'a> Cop<'a> for RedundantSelf<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::Send => self.check(node, cx),
            Kind::Def | Kind::Defs => {
                self.scopes.push(Vec::new());
                self.share_scope(node, self.scopes.len() - 1);
            }
            Kind::Block | Kind::Numblock | Kind::Itblock => {
                let scope = self.scope(node);
                self.share_scope(node, scope);
            }
            Kind::Args => self.declare_arguments(node),
            Kind::Blockarg => self.declare_argument(node),
            Kind::Masgn => self.declare_targets(node.rhs(), node.lhs()),
            Kind::Lvasgn => self.declare_in_value(node.rhs(), node.sym(0)),
            Kind::OrAsgn | Kind::AndAsgn => {
                self.allow_target(node);
                let name = node
                    .lhs()
                    .filter(|target| target.is(Kind::Lvasgn))
                    .and_then(|target| target.sym(0));
                self.declare_in_value(node.rhs(), name);
            }
            Kind::OpAsgn => self.allow_target(node),
            Kind::Resbody => {
                let variable = node.node(1).filter(|variable| variable.is(Kind::Lvasgn));
                self.declare(node, variable.and_then(|variable| variable.sym(0)));
            }
            Kind::InPattern => {
                for variable in node.descendants_of(&[Kind::MatchVar]) {
                    self.declare(node, variable.sym(0));
                }
            }
            _ => {
                for child in node.descendants_of(&[Kind::Lvasgn, Kind::Masgn]) {
                    if child.is(Kind::Lvasgn) {
                        self.declare_in_value(node.condition(), child.sym(0));
                    } else {
                        self.declare_targets(node.condition(), child.lhs());
                    }
                }
            }
        }
    }
}
