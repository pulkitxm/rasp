use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::frozen_string_literal::is_frozen_string_literal;
use crate::cops::shared::magic_comment::{Keyword, MagicComment};
use crate::cops::sorbet::constant::constant_value;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Casgn],
    autocorrect: true,
    incompatible: &[
        "Style/HashAsLastArrayItem",
        "Style/TrailingCommaInArrayLiteral",
        "Style/TrailingCommaInHashLiteral",
    ],
    make: |cx| Box::new(MutableConstant::new(cx)),
    ..CopDef::new("Style/MutableConstant")
};

crate::patterns! {
    IMMUTABLE_OPERATION = r"{
        (const _ _)
        (send (const {nil? cbase} :Struct) :new ...)
        (block (send (const {nil? cbase} :Struct) :new ...) ...)
        (send (const {nil? cbase} :Data) :define ...)
        (block (send (const {nil? cbase} :Data) :define ...) ...)
        (send _ :freeze)
        (send {float int} {:+ :- :* :** :/ :% :<<} _)
        (send _ {:+ :- :* :** :/ :%} {float int})
        (send _ {:== :=== :!= :<= :>= :< :>} _)
        (send (const {nil? cbase} :ENV) :[] _)
        (or (send (const {nil? cbase} :ENV) :[] _) _)
        (send _ {:count :length :size} ...)
        (any_block (send _ {:count :length :size} ...) ...)
    }";
}

struct MutableConstant {
    is_recursive: bool,
    shareable_values: Vec<(usize, bool)>,
}

fn shareable_values(cx: &Cx<'_>) -> Vec<(usize, bool)> {
    cx.lines()
        .filter(|(_, line)| line.to_ascii_lowercase().contains("shareable"))
        .filter_map(|(number, line)| {
            let value = MagicComment::parse(line).value(Keyword::ShareableConstantValue)?;
            let is_shareable = match value.as_str() {
                "none" => false,
                "literal" | "experimental_everything" | "experimental_copy" => true,
                _ => return None,
            };
            Some((number, is_shareable))
        })
        .collect()
}

fn is_range_in_parentheses(node: Node<'_>) -> bool {
    node.is(Kind::Begin)
        && node.child_count() == 1
        && node.node(0).is_some_and(|inner| inner.kind().is_range())
}

fn is_unparenthesized_call(node: Node<'_>) -> bool {
    node.is_call()
        && (node.loc_dot().is_none() || (node.has_arguments() && !node.is_parenthesized()))
}

fn literal_children(node: Node<'_>) -> Vec<Node<'_>> {
    match node.kind() {
        Kind::Array if !node.is_percent_literal() => node
            .child_nodes()
            .filter(|child| !child.is(Kind::Splat))
            .collect(),
        Kind::Hash => node
            .pairs()
            .into_iter()
            .flat_map(Node::child_nodes)
            .collect(),
        _ => Vec::new(),
    }
}

fn splat_value(node: Node<'_>) -> Option<Node<'_>> {
    node.node(0)
        .filter(|splat| node.is(Kind::Array) && node.child_count() == 1 && splat.is(Kind::Splat))?
        .node(0)
}

fn wrap_for_freeze<'a>(fix: &mut Corrector<'a>, node: Node<'a>) {
    let needs_parentheses = node.kind().is_range()
        || node.kind().is_operator_keyword()
        || is_unparenthesized_call(node)
        || node.is_ternary();
    if node.is(Kind::Array) && !node.is_bracketed() {
        fix.wrap(node, "[", "]");
    } else if node.is(Kind::Hash) && !node.is_braces() {
        fix.wrap(node, "{ ", " }");
    } else if needs_parentheses {
        fix.wrap(node, "(", ")");
    }
}

impl MutableConstant {
    fn new(cx: &Cx<'_>) -> Self {
        Self {
            is_recursive: cx.config.truthy("Recursive"),
            shareable_values: shareable_values(cx),
        }
    }

    fn is_frozen(&self, cx: &Cx<'_>, node: Node<'_>) -> bool {
        is_frozen_string_literal(cx, node) || self.is_shareable(cx, node)
    }

    fn is_shareable(&self, cx: &Cx<'_>, node: Node<'_>) -> bool {
        cx.ruby >= 30
            && self
                .shareable_values
                .iter()
                .rfind(|(line, _)| *line <= node.last_line())
                .is_some_and(|(_, is_shareable)| *is_shareable)
    }

    fn is_strict_offense(&self, cx: &Cx<'_>, node: Node<'_>) -> bool {
        !(node.is_assignment()
            || is_frozen_literal(cx, node)
            || node.kind().is_immutable_literal()
            || IMMUTABLE_OPERATION.matches(node)
            || self.is_frozen(cx, node)
            || self.is_immutable_in_parentheses(cx, node))
    }

    fn is_immutable_in_parentheses(&self, cx: &Cx<'_>, node: Node<'_>) -> bool {
        node.is(Kind::Begin)
            && node.child_count() == 1
            && node
                .node(0)
                .is_some_and(|inner| !inner.is_assignment() && !self.is_strict_offense(cx, inner))
    }

    fn is_offense(&self, cx: &Cx<'_>, node: Node<'_>) -> bool {
        if cx.is_style("strict") {
            return self.is_strict_offense(cx, node);
        }
        (is_mutable_literal(cx, node) || (cx.ruby <= 27 && is_range_in_parentheses(node)))
            && !self.is_frozen(cx, node)
    }

    fn mutable_nodes<'a>(&self, cx: &Cx<'a>, node: Node<'a>, found: &mut Vec<Node<'a>>) {
        if let Some(literal) = explicitly_frozen_literal(cx, node).filter(|_| self.is_recursive) {
            for child in literal_children(literal) {
                self.mutable_nodes(cx, child, found);
            }
        } else if self.is_offense(cx, node) {
            found.push(node);
        }
    }

    fn correct<'a>(&self, cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
        if let Some(value) = splat_value(node) {
            let source = value.source();
            if is_range_in_parentheses(value) {
                fix.replace(node, format!("{source}.to_a"));
            } else {
                fix.replace(node, format!("({source}).to_a"));
            }
            fix.insert_after(node, ".freeze");
            return;
        }
        if let Some(pair) = node
            .parent()
            .filter(|parent| parent.is(Kind::Pair) && parent.is_value_omission())
        {
            let key = pair.key().and_then(|key| key.sym(0)).unwrap_or_default();
            fix.replace(pair, format!("{key}: {key}.freeze"));
            return;
        }
        wrap_for_freeze(fix, node);
        fix.insert_after(node, ".freeze");
        if self.is_recursive {
            self.freeze_nested(cx, fix, node);
        }
    }

    fn freeze_nested<'a>(&self, cx: &Cx<'a>, fix: &mut Corrector<'a>, node: Node<'a>) {
        for child in literal_children(node) {
            if let Some(literal) = explicitly_frozen_literal(cx, child) {
                self.freeze_nested(cx, fix, literal);
            } else if is_mutable_literal(cx, child) && !self.is_frozen(cx, child) {
                self.correct(cx, fix, child);
            }
        }
    }
}

fn is_frozen_literal(cx: &Cx<'_>, node: Node<'_>) -> bool {
    cx.ruby >= 30 && (node.is(Kind::Regexp) || node.kind().is_range())
}

fn is_mutable_literal(cx: &Cx<'_>, node: Node<'_>) -> bool {
    node.kind().is_mutable_literal() && !is_frozen_literal(cx, node)
}

fn explicitly_frozen_literal<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Node<'a>> {
    node.receiver().filter(|receiver| {
        node.is(Kind::Send) && node.is_method("freeze") && is_mutable_literal(cx, *receiver)
    })
}

impl<'a> Cop<'a> for MutableConstant {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let value = node.expression().or_else(|| {
            node.parent()
                .filter(|parent| parent.is(Kind::OrAsgn))
                .and_then(Node::expression)
        });
        let Some(value) = value.and_then(|value| constant_value(cx, value)) else {
            return;
        };
        let mut found = Vec::new();
        self.mutable_nodes(cx, value, &mut found);
        for mutable in found {
            cx.add(
                mutable,
                "Freeze mutable objects assigned to constants.",
                |fix| self.correct(cx, fix, mutable),
            );
        }
    }
}
