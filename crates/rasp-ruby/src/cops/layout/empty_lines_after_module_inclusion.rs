use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::empty_lines::{
    insert_blank_line_after, is_enable_directive, is_followed_by_blank_line,
};
use crate::kind::Kind;
use rustc_hash::FxHashMap;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["include", "extend", "prepend"],
    autocorrect: true,
    make: |_| Box::new(EmptyLinesAfterModuleInclusion::default()),
    ..CopDef::new("Layout/EmptyLinesAfterModuleInclusion")
};

#[derive(Default)]
struct EmptyLinesAfterModuleInclusion {
    heredoc_ends: Option<FxHashMap<usize, usize>>,
}

fn heredoc_ends(cx: &Cx<'_>) -> FxHashMap<usize, usize> {
    let mut ends = FxHashMap::default();
    for node in cx.root.into_iter().flat_map(Node::each_node) {
        if let Some(end) = node.loc(LocKey::HeredocEnd) {
            let last = ends.entry(node.first_line()).or_insert(0);
            *last = end.line().max(*last);
        }
    }
    ends
}

fn is_inclusion(node: Node<'_>) -> bool {
    let node = if node.is_modifier_form() {
        node.body()
    } else {
        Some(node)
    };
    node.is_none_or(|n| n.is(Kind::Send) && COP.methods.contains(&n.method_name()))
}

impl<'a> Cop<'a> for EmptyLinesAfterModuleInclusion {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let Some(parent) = node.parent() else {
            return;
        };
        if node.receiver().is_some()
            || !node.has_arguments()
            || parent.is_any_block()
            || parent.is_any(&[
                Kind::Send,
                Kind::Array,
                Kind::If,
                Kind::Rescue,
                Kind::Ensure,
                Kind::And,
                Kind::Or,
            ])
        {
            return;
        }
        let ends = self.heredoc_ends.get_or_insert_with(|| heredoc_ends(cx));
        let line = node.last_line();
        let line = ends.get(&line).map_or(line, |&end| end.max(line));
        if is_followed_by_blank_line(cx, line, is_enable_directive)
            || node.right_sibling().node().is_none_or(is_inclusion)
        {
            return;
        }
        cx.add(node, "Add an empty line after module inclusion.", |fix| {
            let range = cx.src.line_range(line);
            insert_blank_line_after(cx, fix, range, is_enable_directive);
        });
    }
}
