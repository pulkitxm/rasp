use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::util::{Space, spaces, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Hash],
    autocorrect: true,
    incompatible: &[
        "Layout/MultilineArrayBraceLayout",
        "Style/TrailingCommaInArrayLiteral",
    ],
    make: |_| Box::new(HashAsLastArrayItem),
    ..CopDef::new("Style/HashAsLastArrayItem")
};

struct HashAsLastArrayItem;

fn is_expected_last_item(node: Node<'_>, array: Node<'_>, wants_braces: bool) -> bool {
    let values: Vec<_> = array.child_nodes().collect();
    let is_done = values
        .iter()
        .all(|value| value.is(Kind::Hash) && value.is_braces() == wants_braces);
    let is_last = match values[..] {
        [.., before, last] => last.same(node) && !before.is(Kind::Hash),
        _ => true,
    };
    !is_done && is_last
}

fn check_braces<'a>(cx: &Cx<'a>, node: Node<'a>, array: Node<'a>) {
    cx.add(node, "Wrap hash in `{` and `}`.", |fix| {
        if node.is_single_line() || node.first_line() == array.first_line() {
            fix.wrap(node, "{", "}");
        } else {
            let indent = spaces(node.column());
            fix.wrap(node, format!("{{\n{indent}"), format!("\n{indent}}}"));
        }
    });
}

fn check_no_braces<'a>(cx: &Cx<'a>, node: Node<'a>) {
    let (Some(begin), Some(end)) = (node.loc_begin(), node.loc_end()) else {
        return;
    };
    cx.add(node, "Omit the braces around the hash.", |fix| {
        let after = with_surrounding_space(node, Space::RIGHT).end();
        if cx.src.char(after.begin_pos()) == Some(',') {
            fix.remove(after.resize(1));
        }
        fix.remove(begin);
        fix.remove(end);
    });
}

impl<'a> Cop<'a> for HashAsLastArrayItem {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(array) = node.parent().filter(|parent| parent.is(Kind::Array)) else {
            return;
        };
        let wants_braces = cx.is_style("braces");
        if node.is_braces() == wants_braces
            || !array.is_square_brackets()
            || node.node(0).is_some_and(|first| first.is(Kind::Kwsplat))
            || !is_expected_last_item(node, array, wants_braces)
        {
            return;
        }
        if wants_braces {
            check_braces(cx, node, array);
        } else if node.child_count() > 0 {
            check_no_braces(cx, node);
        }
    }
}
