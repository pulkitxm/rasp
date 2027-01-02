use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::reparse::is_correction_parsable;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Def, Kind::Defs],
    autocorrect: true,
    make: |_| Box::new(BlockMethodDefinition::default()),
    ..CopDef::new("Sorbet/BlockMethodDefinition")
};

crate::patterns! {
    CLASS_METHODS = r"(block (send nil? :class_methods) _ _)";
    CONCERN = r"(send nil? :extend (const (const {nil? cbase} :ActiveSupport) :Concern))";
}

const MESSAGE: &str = "Do not define methods in blocks (use `define_method` as a workaround).";
const SCOPES: &[Kind] = &[
    Kind::Class,
    Kind::Def,
    Kind::Defs,
    Kind::Module,
    Kind::Sclass,
];
const CLASS_BODIES: &[&str] = &[
    "class_eval",
    "class_exec",
    "class_methods",
    "context",
    "describe",
    "included",
    "module_eval",
    "module_exec",
    "prepended",
];
const VARIABLES: &[Kind] = &[
    Kind::Arg,
    Kind::Blockarg,
    Kind::Kwarg,
    Kind::Kwoptarg,
    Kind::Kwrestarg,
    Kind::Lvasgn,
    Kind::MatchVar,
    Kind::Optarg,
    Kind::Restarg,
];

type Names<'a> = Rc<FxHashSet<&'a str>>;

#[derive(Default)]
struct BlockMethodDefinition<'a> {
    names: FxHashMap<u32, Names<'a>>,
}

fn is_concern(module: Node<'_>) -> bool {
    let body = module.body().filter(|body| body.is(Kind::Begin));
    body.is_some_and(|body| {
        body.child_nodes()
            .any(|statement| CONCERN.matches(statement))
    })
}

fn is_forbidding(block: Node<'_>) -> bool {
    let is_assigned = block.parent().is_some_and(|parent| parent.is(Kind::Casgn));
    let is_concern_block = || {
        CLASS_METHODS.matches(block) && block.ancestor_of(&[Kind::Module]).is_some_and(is_concern)
    };
    !is_assigned && !is_concern_block()
}

fn is_class_body(block: Node<'_>) -> bool {
    let Some(call) = block.send_node() else {
        return false;
    };
    let is_new_class = |receiver: Node<'_>| {
        let name = receiver.const_name();
        let name = name.as_deref().unwrap_or_default();
        match call.method_name() {
            "new" => ["Class", "Module", "Struct"].contains(&name.trim_start_matches(':')),
            "define" => name.trim_start_matches(':') == "Data",
            _ => false,
        }
    };
    call.is_method_in(CLASS_BODIES) || call.receiver().is_some_and(is_new_class)
}

fn defines_on_a_class(method: Node<'_>) -> bool {
    let mut around = method.ancestors();
    method.is(Kind::Defs)
        || around
            .find(|scope| scope.is_any_block())
            .is_some_and(is_class_body)
}

fn collect_names<'a>(scope: Node<'a>, names: &mut FxHashSet<&'a str>) {
    let mut open: Vec<_> = scope.child_nodes().collect();
    while let Some(node) = open.pop() {
        if node.is_any(VARIABLES) {
            names.extend(node.sym(0));
        }
        if !node.is_any(SCOPES) && !node.is_any_block() {
            open.extend(node.child_nodes());
        }
    }
}

fn is_bound_to_method(node: Node<'_>) -> bool {
    node.is_any(&[Kind::Yield, Kind::Zsuper])
        || (node.is(Kind::Send)
            && node.receiver().is_none()
            && node.is_method_in(&["binding", "block_given?", "iterator?"]))
}

fn is_modifier_argument(node: Node<'_>) -> bool {
    node.is_argument()
        && node
            .parent()
            .is_some_and(|parent| !parent.is_parenthesized())
}

impl<'a> BlockMethodDefinition<'a> {
    fn names_around(&mut self, scope: Node<'a>) -> Names<'a> {
        if let Some(names) = self.names.get(&scope.id()) {
            return Rc::clone(names);
        }
        let mut names = FxHashSet::default();
        collect_names(scope, &mut names);
        if scope.is_any_block()
            && let Some(outer) = enclosing_scope(scope)
        {
            names.extend(self.names_around(outer).iter().copied());
        }
        let names = Rc::new(names);
        self.names.insert(scope.id(), Rc::clone(&names));
        names
    }

    fn captures_variable(&mut self, method: Node<'a>) -> bool {
        let Some(scope) = enclosing_scope(method) else {
            return false;
        };
        let names = self.names_around(scope);
        let body = method.body().into_iter().flat_map(Node::each_node);
        body.filter_map(variable_name)
            .any(|name| names.contains(name))
    }

    fn is_movable(&mut self, cx: &Cx<'a>, method: Node<'a>) -> bool {
        let is_nested = method.ancestor_of(SCOPES).is_some_and(Node::is_any_def);
        !is_nested
            && (defines_on_a_class(method) || !cx.keeps_code())
            && !method.is_endless()
            && !is_modifier_argument(method)
            && !method.each_node().any(is_bound_to_method)
            && !cx.contains_comment(header(cx, method))
            && !self.captures_variable(method)
    }
}

fn enclosing_scope(node: Node<'_>) -> Option<Node<'_>> {
    node.ancestors()
        .find(|scope| scope.is_any_block() || scope.is_any(SCOPES) || scope.is_root())
}

fn variable_name(node: Node<'_>) -> Option<&str> {
    let is_read = node.is(Kind::Send) && node.receiver().is_none() && !node.has_arguments();
    if is_read {
        Some(node.method_name())
    } else {
        node.sym(0)
            .filter(|_| node.is_any(&[Kind::Lvasgn, Kind::MatchVar]))
    }
}

fn header<'a>(cx: &Cx<'a>, method: Node<'a>) -> Range<'a> {
    cx.range(method.begin_pos(), header_end(cx, method))
}

fn header_end(cx: &Cx<'_>, method: Node<'_>) -> usize {
    if let Some(body) = method.body() {
        return body.begin_pos();
    }
    if method.is_single_line() {
        return method.end_pos();
    }
    let Some(last) = method.last_argument() else {
        return method
            .loc_name()
            .map_or(method.end_pos(), |name| name.end_pos());
    };
    let rest = cx.src.slice(last.end_pos(), method.end_pos());
    let space = rest.chars().take_while(|c| c.is_ascii_whitespace()).count();
    let is_closed = rest.trim_start().starts_with(')');
    last.end_pos() + if is_closed { space + 1 } else { 0 }
}

fn define<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, method: Node<'a>) {
    let name = method.method_name();
    let start = match method.receiver() {
        Some(receiver) => format!("{}.define_singleton_method(:{name}) do", receiver.source()),
        None => format!("define_method(:{name}) do"),
    };
    let arguments: Vec<_> = method.arguments().into_iter().map(Node::source).collect();
    let arguments = if arguments.is_empty() {
        String::new()
    } else {
        format!(" |{}|", arguments.join(", "))
    };
    let indent = spaces(method.column());
    let end = match method.body() {
        Some(_) => format!("\n{indent}  "),
        None if method.is_single_line() => format!("\n{indent}end"),
        None => String::new(),
    };
    fix.replace(header(cx, method), format!("{start}{arguments}{end}"));
}

impl<'a> Cop<'a> for BlockMethodDefinition<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let mut blocks = node.ancestors().filter(|ancestor| ancestor.is_any_block());
        if !blocks.any(is_forbidding) {
            return;
        }
        cx.add(node, MESSAGE, |fix| {
            if self.is_movable(cx, node) && is_correction_parsable(cx, |fix| define(cx, fix, node))
            {
                define(cx, fix, node);
            }
        });
    }
}
