use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::regexp_tree::{Class, RegexpTree};
use crate::kind::Kind;
use crate::util::contents_range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Regexp],
    methods: &["new", "compile"],
    autocorrect: true,
    make: |_| Box::new(UnescapedBracketInRegexp),
    ..CopDef::new("Lint/UnescapedBracketInRegexp")
};

struct UnescapedBracketInRegexp;

const MSG: &str = "Regular expression has `]` without escape.";

fn check<'a>(cx: &Cx<'a>, node: Node<'a>, tree: &RegexpTree) {
    let Some(begin) = node.loc_begin() else {
        return;
    };
    let takes_single_backslash =
        node.is(Kind::Regexp) || node.is_single_quoted() || node.is_percent_literal_of("q");
    let escaped = if takes_single_backslash {
        r"\]"
    } else {
        r"\\]"
    };
    let mut skips_closer = false;
    for expression in tree.expressions() {
        if expression.class() == Class::Set && expression.children().next().is_none() {
            skips_closer = true;
        }
        if expression.class() != Class::Literal {
            continue;
        }
        let mut previous = None;
        for (index, c) in expression.text().chars().enumerate() {
            let is_bracket = c == ']' && previous != Some('\\');
            previous = Some(c);
            if !is_bracket || std::mem::take(&mut skips_closer) {
                continue;
            }
            let position = expression.start() + index;
            if position == 0 {
                continue;
            }
            let location = cx.range(begin.end_pos() + position, begin.end_pos() + position + 1);
            cx.add(location, MSG, |fix| fix.replace(location, escaped));
        }
    }
}

fn check_constructor<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let is_constructor = node.is(Kind::Send)
        && node.is_method_in(&["new", "compile"])
        && node
            .receiver()
            .is_some_and(|receiver| receiver.is_global_const("Regexp"));
    let Some(text) = node
        .node(2)
        .filter(|text| is_constructor && text.is(Kind::Str))
    else {
        return;
    };
    let Some(value) = text.str_value() else {
        return;
    };
    if contents_range(text).is_some_and(|contents| contents.is(value))
        && let Some(tree) = RegexpTree::parse(value.to_owned(), false)
    {
        check(cx, text, &tree);
    }
}

impl<'a> Cop<'a> for UnescapedBracketInRegexp {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        if node.is(Kind::Regexp) {
            if let Some(tree) = RegexpTree::of(node) {
                check(cx, node, &tree);
            }
        } else if !node.descendants().any(|n| n.is(Kind::Dstr)) {
            for constructor in node.each_node() {
                check_constructor(cx, constructor);
            }
        }
    }
}
