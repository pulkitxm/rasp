use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::allowed_methods::is_allowed_method;
use crate::cops::shared::allowed_pattern::AllowedPatterns;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    autocorrect: true,
    incompatible: &[
        "Style/MethodCallWithArgsParentheses",
        "Style/NestedParenthesizedCalls",
    ],
    make: |cx| {
        Box::new(NumberConversion {
            patterns: AllowedPatterns::new(cx),
            classes: cx.config.strings("AllowedClasses"),
        })
    },
    ..CopDef::new("Lint/NumberConversion")
};

struct NumberConversion {
    patterns: AllowedPatterns,
    classes: Vec<String>,
}

const CONVERSION_METHODS: &[&str] = &[
    "Integer", "Float", "Complex", "Rational", "to_i", "to_f", "to_c", "to_r",
];

fn strict_conversion(method: &str, number: &str) -> Option<String> {
    Some(match method {
        "to_i" => format!("Integer({number}, 10)"),
        "to_f" => format!("Float({number})"),
        "to_c" => format!("Complex({number})"),
        "to_r" => format!("Rational({number})"),
        _ => return None,
    })
}

fn message(current: &str, corrected: &str) -> String {
    format!(
        "Replace unsafe number conversion with number class parsing, instead of using \
         `{current}`, use stricter `{corrected}`."
    )
}

fn is_content_removed<'a>(cx: &Cx<'a>, node: Node<'a>, receiver: Node<'a>) -> bool {
    receiver.last_line() != node.last_line()
        && cx
            .tokens_within(receiver.range().end().join(node.range().end()))
            .iter()
            .any(|token| token.is_comment() || token.is("tSTRING_END"))
}

fn top_receiver(node: Node<'_>) -> Node<'_> {
    std::iter::successors(Some(node), |node| node.receiver())
        .last()
        .unwrap_or(node)
}

fn symbol_method(argument: Node<'_>) -> Option<&str> {
    let symbol = if argument.is(Kind::BlockPass) {
        argument.node(0)?
    } else {
        argument
    };
    symbol.sym(0).filter(|_| symbol.is(Kind::Sym))
}

impl NumberConversion {
    fn is_allowed_receiver(&self, cx: &Cx<'_>, receiver: Node<'_>) -> bool {
        if receiver.kind().is_numeric() {
            return true;
        }
        if receiver.is_call() {
            let name = receiver.method_name();
            if CONVERSION_METHODS.contains(&name)
                || is_allowed_method(cx.config, name)
                || self.patterns.matches(cx, name)
            {
                return true;
            }
        }
        let top = top_receiver(receiver);
        top.is(Kind::Const)
            && top
                .const_name()
                .is_some_and(|name| self.classes.contains(&name))
    }

    fn check_call<'a>(&self, cx: &Cx<'a>, node: Node<'a>) {
        let Some(receiver) = node.receiver().filter(|_| node.child_count() == 2) else {
            return;
        };
        let Some(corrected) = strict_conversion(node.method_name(), receiver.source()) else {
            return;
        };
        if self.is_allowed_receiver(cx, receiver) {
            return;
        }
        let operator = if node.is(Kind::Csend) { "&." } else { "." };
        let current = format!("{}{operator}{}", receiver.source(), node.method_name());
        cx.add(node, message(&current, &corrected), |fix| {
            if node.each_node().any(|n| n.is(Kind::Csend))
                || cx.is_part_of_ignored_node(node)
                || is_content_removed(cx, node, receiver)
            {
                return;
            }
            fix.replace(node, &corrected);
            cx.ignore_node(node);
        });
    }
}

fn check_symbol<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let Some(argument) = node
        .node(2)
        .filter(|_| node.child_count() == 3 && !node.is_operator_method())
    else {
        return;
    };
    let Some(conversion) = symbol_method(argument).and_then(|name| strict_conversion(name, "i"))
    else {
        return;
    };
    let block = format!("{{ |i| {conversion} }}");
    cx.add(node, message(argument.source(), &block), |fix| {
        if cx.is_part_of_ignored_node(node) {
            return;
        }
        if node.is_parenthesized()
            && let (Some(begin), Some(end)) = (node.loc_begin(), node.loc_end())
        {
            fix.replace(begin, " ");
            fix.remove(end);
        }
        fix.replace(argument, &block);
    });
}

impl<'a> Cop<'a> for NumberConversion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check_call(cx, node);
        check_symbol(cx, node);
    }
}
