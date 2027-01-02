use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::sexp::to_sexp;
use crate::kind::Kind;
use std::fmt::Write as _;

use rustc_hash::FxHashMap;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Send, Kind::Undef, Kind::Alias, Kind::Def],
    make: |_| Box::new(DuplicateMethods::default()),
    ..CopDef::new("Lint/DuplicateMethods")
};

crate::regexes! {
    SINGLETON = r"(?:(.*)::)#<Class:\1>|#<Class:(.*)>(?:::)?";
}

#[derive(Default)]
struct DuplicateMethods<'a> {
    definitions: FxHashMap<String, Node<'a>>,
    guarded: Vec<(Kind, String)>,
}

struct Method {
    name: String,
    scope: Option<String>,
}

impl Method {
    const fn new(name: String) -> Self {
        Self { name, scope: None }
    }
}

fn is_inside_condition(node: Node<'_>) -> bool {
    node.ancestor_of(&[Kind::If, Kind::Case, Kind::CaseMatch])
        .is_some()
}

fn name_of(node: Node<'_>) -> Option<&str> {
    match node.kind() {
        Kind::Sym => node.sym(0),
        Kind::Str => node.str_value(),
        _ => None,
    }
}

fn names_of<'a>(nodes: &[Node<'a>]) -> Option<Vec<&'a str>> {
    let names: Option<Vec<_>> = nodes.iter().map(|node| name_of(*node)).collect();
    names.filter(|names| !names.is_empty())
}

fn sym_name(node: Node<'_>) -> Option<&str> {
    node.sym(0).filter(|_| node.is(Kind::Sym))
}

fn new_block_constant(node: Node<'_>) -> Option<&str> {
    let send = node
        .send_node()
        .filter(|send| node.is(Kind::Block) && send.is(Kind::Send) && send.is_method("new"))?;
    let constant = send.receiver().filter(|r| r.is(Kind::Const))?;
    Some(constant.short_name()).filter(|name| matches!(*name, "Class" | "Module"))
}

fn anonymous_class_block(node: Node<'_>) -> Option<Node<'_>> {
    let block = node
        .ancestor_of(&[Kind::Block])
        .filter(|block| new_block_constant(*block).is_some())?;
    let is_assigned = block.parent().is_some_and(|p| p.is(Kind::Lvasgn));
    let is_in_other_object = node.ancestors().any(|ancestor| {
        ancestor.is(Kind::Sclass) && !ancestor.node(0).is_some_and(|n| n.is(Kind::Self_))
    });
    (!is_assigned && !is_in_other_object).then_some(block)
}

fn anonymous_scope(block: Node<'_>) -> Option<String> {
    let parent = block.parent().filter(|parent| {
        parent.is_any_block()
            || parent.is_call()
            || parent.is_any_def()
            || parent.is_any(&[Kind::Begin, Kind::Casgn, Kind::Ivasgn])
    })?;
    let receiver = parent.receiver().filter(|receiver| {
        new_block_constant(*receiver).is_none()
            && !(parent.is_call() && new_block_constant(block) == Some("Class"))
    });
    if let Some(receiver) = receiver {
        Some(format!("{}.{}", receiver.source(), parent.method_name()))
    } else if !parent.is(Kind::Begin) || parent.parent().is_some_and(Node::is_any_block) {
        Some(block.begin_pos().to_string())
    } else {
        None
    }
}

fn humanize_scope(scope: &str) -> String {
    let singleton = scope
        .contains("#<Class:")
        .then(|| SINGLETON.captures(scope))
        .flatten();
    let scope = singleton.map_or_else(
        || scope.to_owned(),
        |found| {
            let name = found.get(1).or_else(|| found.get(2));
            let (begin, end) = found.get(0).map_or((0, 0), |m| (m.start(), m.end()));
            format!(
                "{}{}.{}",
                &scope[..begin],
                name.map_or("", |name| name.as_str()),
                &scope[end..]
            )
        },
    );
    if scope.ends_with('.') {
        scope
    } else {
        format!("{scope}#")
    }
}

fn enclosing_of(block: Node<'_>) -> String {
    match block.parent_module_name() {
        Some(name) if name == "Object" => name,
        name => format!("{}::Object", name.unwrap_or_default()),
    }
}

fn instance_method(node: Node<'_>, name: &str) -> Option<Method> {
    if let Some(scope) = node.parent_module_name() {
        return Some(Method::new(format!("{}{name}", humanize_scope(&scope))));
    }
    if let Some(block) = anonymous_class_block(node) {
        let mut scope = enclosing_of(block);
        if node.ancestor_of(&[Kind::Sclass]).is_some() {
            scope = format!("#<Class:{scope}>");
        }
        return Some(Method {
            name: format!("{}{name}", humanize_scope(&scope)),
            scope: anonymous_scope(block),
        });
    }
    let object = node.ancestor_of(&[Kind::Sclass])?.node(0)?;
    object
        .is(Kind::Send)
        .then(|| Method::new(format!("{}.{name}", object.method_name())))
}

fn key(node: Node<'_>, method: &Method) -> String {
    let mut key = node
        .ancestors()
        .find(|ancestor| ancestor.is_any_def())
        .map_or_else(String::new, |outer| format!("{}.", outer.method_name()));
    key.push_str(&method.name);
    if let Some(scope) = &method.scope {
        _ = write!(key, "@{scope}");
    }
    key
}

fn defined_constant(node: Node<'_>) -> Option<Node<'_>> {
    node.defined_module_name()?;
    if node.is(Kind::Casgn) {
        Some(node)
    } else {
        node.node(0)
    }
}

fn qualified_name(enclosing: Option<&str>, constant: Node<'_>) -> String {
    let name = constant.namespace().map_or_else(
        || constant.short_name().to_owned(),
        |space| {
            format!(
                "{}::{}",
                space.const_name().unwrap_or_default(),
                constant.short_name()
            )
        },
    );
    if enclosing == Some("Object") {
        name
    } else {
        format!("{}::{name}", enclosing.unwrap_or_default())
    }
}

fn lookup_constant(node: Node<'_>, name: &str) -> String {
    for ancestor in node.ancestors() {
        if !ancestor.is_any(&[Kind::Class, Kind::Module, Kind::Casgn]) {
            continue;
        }
        let mut current = defined_constant(ancestor);
        while let Some(constant) = current {
            if constant.sym(1) == Some(name) {
                return qualified_name(ancestor.parent_module_name().as_deref(), constant);
            }
            current = constant.namespace();
        }
    }
    to_sexp(node, 0)
}

fn delegate_names<'a>(node: Node<'a>) -> Option<Vec<String>> {
    let arguments = node.arguments();
    let (options, methods) = arguments.split_last()?;
    let value = |key: &str| {
        options
            .pairs()
            .into_iter()
            .find(|pair| pair.key().and_then(sym_name) == Some(key))
            .and_then(Node::value)
    };
    let has_target = options.pairs().into_iter().any(|pair| {
        pair.key().and_then(sym_name) == Some("to") && pair.value().and_then(name_of).is_some()
    });
    if !options.is(Kind::Hash) || !has_target {
        return None;
    }
    let prefix = value("prefix").and_then(|prefix| match prefix.kind() {
        Kind::True => value("to").and_then(name_of),
        _ => name_of(prefix),
    });
    let names = names_of(methods)?.into_iter();
    Some(match prefix {
        Some(prefix) => names.map(|name| format!("{prefix}_{name}")).collect(),
        None => names.map(str::to_owned).collect(),
    })
}

impl<'a> DuplicateMethods<'a> {
    fn found_method(&mut self, cx: &Cx<'a>, node: Node<'a>, method: &Method) {
        let key = key(node, method);
        let Some(&first) = self.definitions.get(&key) else {
            self.definitions.insert(key, node);
            return;
        };
        if let Some(scope) = node.ancestor_of(&[Kind::Rescue, Kind::Ensure]) {
            let entry = (scope.kind(), key);
            if !self.guarded.contains(&entry) {
                self.definitions.insert(entry.1.clone(), node);
                self.guarded.push(entry);
                return;
            }
        }
        let path = cx.all.smart_path(cx.path());
        let message = format!(
            "Method `{}` is defined at both {path}:{} and {path}:{}.",
            method.name,
            first.first_line(),
            node.first_line()
        );
        let range = match (node.loc_keyword(), node.loc_name()) {
            (Some(keyword), Some(name)) if node.is_any_def() => keyword.join(name),
            _ => node.range(),
        };
        cx.offense(range, message);
    }

    fn found_instance_method(&mut self, cx: &Cx<'a>, node: Node<'a>, name: &str) {
        if let Some(method) = instance_method(node, name) {
            self.found_method(cx, node, &method);
        }
    }

    fn removed_instance_method(&mut self, node: Node<'a>, name: &str) {
        if let Some(method) = instance_method(node, name) {
            self.definitions.remove(&key(node, &method));
        }
    }

    fn found_singleton_method(&mut self, cx: &Cx<'a>, node: Node<'a>) {
        let Some(receiver) = node.receiver() else {
            return;
        };
        let name = node.method_name();
        let method = match receiver.kind() {
            Kind::Const => Method::new(format!(
                "{}.{name}",
                lookup_constant(node, receiver.short_name())
            )),
            Kind::Self_ => {
                if let Some(enclosing) = node.parent_module_name() {
                    Method::new(format!("{enclosing}.{name}"))
                } else if let Some(block) = anonymous_class_block(node) {
                    Method {
                        name: format!("{}.{name}", enclosing_of(block)),
                        scope: anonymous_scope(block),
                    }
                } else {
                    return;
                }
            }
            _ => return,
        };
        self.found_method(cx, node, &method);
    }

    fn found_attributes(&mut self, cx: &Cx<'a>, node: Node<'a>, arguments: &[Node<'a>]) {
        let method = node.method_name();
        let is_attr = method == "attr";
        let names = if is_attr {
            arguments.get(..1).unwrap_or_default()
        } else {
            arguments
        };
        let is_flagged = is_attr && matches!(arguments, [_, flag] if flag.is(Kind::True));
        for name in names.iter().filter_map(|name| sym_name(*name)) {
            if method != "attr_writer" {
                self.found_instance_method(cx, node, name);
            }
            if is_flagged || matches!(method, "attr_writer" | "attr_accessor") {
                self.found_instance_method(cx, node, &format!("{name}="));
            }
        }
    }

    fn check_send(&mut self, cx: &Cx<'a>, node: Node<'a>) {
        let arguments = node.arguments();
        if node.receiver().is_some() || arguments.is_empty() {
            return;
        }
        let method = node.method_name();
        let names = match (method, arguments.as_slice()) {
            ("alias_method", &[name, original]) => match (sym_name(name), sym_name(original)) {
                (Some(name), Some(original)) if name != original => Some(vec![name]),
                _ => None,
            },
            ("attr_reader" | "attr_writer" | "attr_accessor" | "attr", arguments) => {
                self.found_attributes(cx, node, arguments);
                return;
            }
            ("remove_method" | "undef_method", arguments) => {
                for name in names_of(arguments).unwrap_or_default() {
                    self.removed_instance_method(node, name);
                }
                return;
            }
            ("def_delegator" | "def_instance_delegator", arguments) => names_of(arguments)
                .filter(|names| matches!(names.len(), 2 | 3))
                .and_then(|names| names.last().map(|name| vec![*name])),
            ("def_delegators" | "def_instance_delegators", arguments) => {
                names_of(arguments).map(|names| names.into_iter().skip(1).collect())
            }
            _ => None,
        };
        let delegated = if cx.all.active_support_extensions_enabled()
            && self.is_delegating(cx, method)
            && let Some(names) = delegate_names(node)
        {
            names
        } else {
            names.into_iter().flatten().map(str::to_owned).collect()
        };
        if !is_inside_condition(node) {
            for name in delegated {
                self.found_instance_method(cx, node, &name);
            }
        }
    }

    fn is_delegating(&self, cx: &Cx<'a>, method: &str) -> bool {
        if cx.config.get("DelegatingMethods").is_none() {
            return method == "delegate";
        }
        cx.config
            .strings("DelegatingMethods")
            .iter()
            .any(|name| name == method)
    }
}

impl<'a> Cop<'a> for DuplicateMethods<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::Send => self.check_send(cx, node),
            Kind::Undef => {
                for name in node.child_nodes().filter_map(sym_name) {
                    self.removed_instance_method(node, name);
                }
            }
            _ if is_inside_condition(node) => {}
            Kind::Def => self.found_instance_method(cx, node, node.method_name()),
            Kind::Defs => self.found_singleton_method(cx, node),
            _ => {
                if let (Some(name), Some(original)) = (
                    node.node(0).and_then(sym_name),
                    node.node(1).and_then(sym_name),
                ) && name != original
                {
                    self.found_instance_method(cx, node, name);
                }
            }
        }
    }
}
