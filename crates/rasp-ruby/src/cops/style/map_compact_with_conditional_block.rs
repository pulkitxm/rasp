use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["compact", "filter_map"],
    autocorrect: true,
    make: |_| Box::new(MapCompactWithConditionalBlock),
    ..CopDef::new("Style/MapCompactWithConditionalBlock")
};

struct MapCompactWithConditionalBlock;

crate::patterns! {
    CONDITIONAL_BLOCK = r"(block
      (call _ {:map :filter_map})
      (args
        $(arg _))
      {
        (if $_ $(lvar _) {next nil?})
        (if $_ {next nil?} $(lvar _))
        (if $_ (next $(lvar _)) {next nil nil?})
        (if $_ {next nil nil?} (next $(lvar _)))
        (begin
          {
            (if $_ next nil?)
            (if $_ nil? next)
          }
          $(lvar _))
        (begin
          {
            (if $_ (next $(lvar _)) nil?)
            (if $_ nil? (next $(lvar _)))
          }
          (nil))
      })";
}

struct Selection<'a> {
    argument: Node<'a>,
    condition: Node<'a>,
    returned: Node<'a>,
}

fn selection<'a>(block: Option<Node<'a>>) -> Option<Selection<'a>> {
    let found = CONDITIONAL_BLOCK.captures(block?)?;
    let nodes: Vec<_> = found.iter().filter_map(|capture| capture.node()).collect();
    match *nodes {
        [argument, condition, returned] => Some(Selection {
            argument,
            condition,
            returned,
        }),
        _ => None,
    }
}

fn is_truthy_branch_for_if(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        if parent.is_if() || parent.is_ternary() {
            parent.if_branch() == Some(node)
        } else {
            parent.is_unless() && parent.else_branch() == Some(node)
        }
    })
}

fn is_truthy_branch_for_guard(cx: &Cx<'_>, node: Node<'_>) -> bool {
    let Some(guard) = node.left_sibling().node() else {
        return false;
    };
    let Some(branch) = guard.if_branch() else {
        cx.abort();
        return false;
    };
    guard.is_if() == branch.has_arguments()
}

fn is_truthy_branch(cx: &Cx<'_>, node: Node<'_>) -> bool {
    match node.parent() {
        Some(parent) if parent.is(Kind::Begin) => is_truthy_branch_for_guard(cx, node),
        Some(parent) if parent.is(Kind::Next) => is_truthy_branch_for_if(parent),
        _ => is_truthy_branch_for_if(node),
    }
}

fn check<'a>(cx: &Cx<'a>, node: Node<'a>, found: &Selection<'a>, range: Range<'a>, current: &str) {
    if found.argument.sym(0) != found.returned.sym(0)
        || found.condition.parent().is_some_and(Node::is_elsif)
    {
        return;
    }
    let method = if is_truthy_branch(cx, found.returned) {
        "select"
    } else {
        "reject"
    };
    let is_enabled = cx.is_enabled_at(range);
    if is_enabled && cx.is_part_of_ignored_node(node) {
        return;
    }
    let message = format!("Replace `{current}` with `{method}`.");
    let is_reported = cx.add(range, message, |fix| {
        let (argument, condition) = (found.argument.source(), found.condition.source());
        fix.replace(range, format!("{method} {{ |{argument}| {condition} }}"));
    });
    if is_reported && is_enabled {
        cx.ignore_node(node);
    }
}

impl<'a> Cop<'a> for MapCompactWithConditionalBlock {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(selector) = node.loc_selector() else {
            return;
        };
        if let Some(found) = selection(node.receiver()) {
            let map = node.receiver().and_then(Node::send_node);
            if let Some((map, map_selector)) = map.and_then(|map| Some((map, map.loc_selector()?)))
                && node.is_method("compact")
                && !node.has_arguments()
            {
                let current = format!("{} {{ ... }}.compact", map.method_name());
                let range = map_selector.with_end(node.end_pos());
                check(cx, node, &found, range, &current);
            }
        } else if node.is_method("filter_map")
            && let Some(block) = node.parent()
            && let Some(found) = selection(Some(block))
        {
            let range = selector.with_end(block.end_pos());
            check(cx, node, &found, range, "filter_map { ... }");
        }
    }
}
