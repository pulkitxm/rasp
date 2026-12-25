use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["=~", "===", "!~", "match", "match?"],
    autocorrect: true,
    make: |_| Box::new(ExactRegexpMatch),
    ..CopDef::new("Style/ExactRegexpMatch")
};

crate::regexes! {
    EXACT = r"\A\\A((?:[^\\.^$|\[()?*+{]|\{(?!(?:[0-9]+,?[0-9]*|,[0-9]+)\}))+)\\z";
}

struct ExactRegexpMatch;

fn plain_regexp<'a>(node: Node<'a>) -> Option<&'a str> {
    let is_plain = node.is(Kind::Regexp)
        && node.child_count() == 2
        && node.node(0).is_some_and(|text| text.is(Kind::Str))
        && node
            .node(1)
            .is_some_and(|options| options.child_count() == 0);
    is_plain.then(|| node.node(0)?.str_value()).flatten()
}

fn has_alternation(regexp: &str) -> bool {
    let (mut set_depth, mut group_depth) = (0, 0);
    let mut chars = regexp.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => _ = chars.next(),
            '[' => set_depth += 1,
            ']' if set_depth > 0 => set_depth -= 1,
            '(' if set_depth == 0 => group_depth += 1,
            ')' if set_depth == 0 => group_depth -= 1,
            '|' if set_depth == 0 && group_depth == 0 => return true,
            _ => {}
        }
    }
    false
}

fn exact_text(regexp: &str) -> Option<&str> {
    let found = EXACT.captures(regexp)?;
    let rest = &regexp[found.get(0)?.end()..];
    let text = found.get(1)?.range();
    (!has_alternation(rest)).then(|| &regexp[text])
}

fn is_boolean_result(node: Node<'_>) -> bool {
    node.is(Kind::Send) && node.is_method_in(&["===", "!~", "match?"])
}

fn is_truthiness_only(node: Node<'_>) -> bool {
    let Some(parent) = node.parent().filter(|_| node.is_value_used()) else {
        return true;
    };
    match parent.kind() {
        Kind::Begin | Kind::And | Kind::Or => is_truthiness_only(parent),
        Kind::If | Kind::While | Kind::Until => parent
            .condition()
            .is_some_and(|condition| condition.same(node)),
        _ => parent.is(Kind::Send) && parent.is_method("!"),
    }
}

fn needs_parentheses(node: Node<'_>) -> bool {
    node.parent()
        .filter(|parent| parent.is_call())
        .is_some_and(|parent| {
            parent
                .receiver()
                .is_some_and(|receiver| receiver.same(node))
                || (parent.is_operator_method() && !parent.is_method("[]"))
        })
}

impl<'a> Cop<'a> for ExactRegexpMatch {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(receiver), Some(argument), 3) =
            (node.receiver(), node.first_argument(), node.child_count())
        else {
            return;
        };
        let (regexp, subject) = if node.is_method("===") {
            if !node.is(Kind::Send) {
                return;
            }
            (receiver, argument)
        } else {
            (argument, receiver)
        };
        let Some(text) = plain_regexp(regexp).and_then(exact_text) else {
            return;
        };
        let operator = if node.is_method("!~") { "!=" } else { "==" };
        let text = text.replace('\\', "\\\\").replace('\'', "\\'");
        let prefer = format!("{} {operator} '{text}'", subject.source());
        cx.add(node, format!("Use `{prefer}`."), |fix| {
            if !is_boolean_result(node) && !is_truthiness_only(node) {
                return;
            }
            if needs_parentheses(node) {
                fix.replace(node, format!("({prefer})"));
            } else {
                fix.replace(node, &prefer);
            }
        });
    }
}
