use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::cops::shared::configurable_naming::{ForbiddenNames, is_valid_name};
use crate::kind::Kind;
use crate::node::OPERATOR_METHODS;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Defs, Kind::Send, Kind::Alias, Kind::Def],
    methods: &[
        "define_method",
        "define_singleton_method",
        "new",
        "define",
        "alias_method",
        "attr",
        "attr_reader",
        "attr_writer",
        "attr_accessor",
    ],
    make: |cx| {
        Box::new(MethodName {
            allowed: AllowedPatterns::new(cx),
            forbidden: ForbiddenNames::new(cx),
        })
    },
    ..CopDef::new("Naming/MethodName")
};

struct MethodName {
    allowed: AllowedPatterns,
    forbidden: ForbiddenNames,
}

fn literal_name(node: Node<'_>) -> Option<&str> {
    match node.kind() {
        Kind::Sym => node.sym(0),
        Kind::Str => node.str_value(),
        _ => None,
    }
}

fn accessor_arguments(node: Node<'_>) -> Option<Vec<Node<'_>>> {
    (node.receiver().is_none()
        && node.is_method_in(&["attr_reader", "attr_writer", "attr_accessor", "attr"])
        && node.has_arguments())
    .then(|| node.arguments())
}

fn after_selector(node: Node<'_>) -> Range<'_> {
    node.loc_selector().map_or_else(
        || node.range(),
        |selector| {
            node.src().range(
                selector.end_pos() + 1,
                node.end_pos().max(selector.end_pos() + 1),
            )
        },
    )
}

impl MethodName {
    fn check<'a>(&self, cx: &Cx<'a>, node: Node<'a>, name: &str, at: Range<'a>) {
        if !is_valid_name(cx, node, name) {
            cx.offense(at, format!("Use {} for method names.", cx.style()));
        }
    }

    fn forbid<'a>(cx: &Cx<'a>, name_node: impl crate::rewriter::Ranged<'a>, name: &str) {
        cx.offense(
            name_node,
            format!("`{name}` is forbidden, use another method name instead."),
        );
    }

    fn check_literal<'a>(&self, cx: &Cx<'a>, node: Node<'a>, name_node: Node<'a>) {
        let Some(name) = literal_name(name_node) else {
            return;
        };
        if self.allowed.matches(cx, name) {
            return;
        }
        if self.forbidden.contains(cx, name) {
            Self::forbid(cx, name_node, name);
        } else if !OPERATOR_METHODS.contains(&name) {
            self.check(cx, node, name, after_selector(node));
        }
    }

    fn check_accessors<'a>(&self, cx: &Cx<'a>, node: Node<'a>, arguments: &[Node<'a>]) {
        for name in arguments
            .iter()
            .filter_map(|argument| literal_name(*argument))
        {
            if self.allowed.matches(cx, name) {
                continue;
            }
            if !self.forbidden.contains(cx, name) {
                self.check(cx, node, name, after_selector(node));
            } else if let Some(last) = arguments.last() {
                Self::forbid(cx, *last, literal_name(*last).unwrap_or_default());
            }
        }
    }

    fn check_send<'a>(&self, cx: &Cx<'a>, node: Node<'a>) {
        let arguments = node.arguments();
        let is_constructor = |class: &str, method: &str| {
            node.is_method(method) && node.receiver().is_some_and(|r| r.is_global_const(class))
        };
        if node.is_method_in(&["define_method", "define_singleton_method"]) {
            if let Some(first) = arguments.first() {
                self.check_literal(cx, node, *first);
            }
        } else if is_constructor("Struct", "new") || is_constructor("Data", "define") {
            let has_class_name =
                node.is_method("new") && arguments.first().is_some_and(|a| a.is(Kind::Str));
            for name in arguments.into_iter().skip(usize::from(has_class_name)) {
                self.check_literal(cx, name, name);
            }
        } else if node.is_method("alias_method") {
            if let [first, _] = *arguments {
                self.check_literal(cx, first, first);
            }
        } else if let Some(arguments) = accessor_arguments(node) {
            self.check_accessors(cx, node, &arguments);
        }
    }

    fn check_def<'a>(&self, cx: &Cx<'a>, node: Node<'a>) {
        let name = node.method_name();
        let Some(range) = node.loc_name() else {
            return;
        };
        if node.is_operator_method() || self.allowed.matches(cx, name) {
            return;
        }
        if self.forbidden.contains(cx, name) {
            Self::forbid(cx, range, name);
        } else {
            self.check(cx, node, name, range);
        }
    }
}

impl<'a> Cop<'a> for MethodName {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::Send => self.check_send(cx, node),
            Kind::Alias => {
                if let Some(name) = node.node(0).filter(|name| name.is(Kind::Sym)) {
                    self.check_literal(cx, name, name);
                }
            }
            _ => self.check_def(cx, node),
        }
    }
}
