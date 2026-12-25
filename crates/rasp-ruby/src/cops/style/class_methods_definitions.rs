use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::visibility_help::node_visibility;
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::{Range, RubyStr, is_space};
use crate::util::spaces;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Sclass, Kind::Defs],
    autocorrect: true,
    make: |_| Box::new(ClassMethodsDefinitions),
    ..CopDef::new("Style/ClassMethodsDefinitions")
};

struct ClassMethodsDefinitions;

fn def_nodes(sclass: Node<'_>) -> Vec<Node<'_>> {
    match sclass.body() {
        Some(body) if body.is(Kind::Def) => vec![body],
        Some(body) if body.is(Kind::Begin) => {
            body.child_nodes().filter(|n| n.is(Kind::Def)).collect()
        }
        _ => Vec::new(),
    }
}

fn is_on_own_lines(range: Range<'_>) -> bool {
    let src = range.src;
    let before = src.slice(src.line_start(range.line()), range.begin_pos());
    let after = src.slice(range.end_pos(), src.line_end(range.last_line()));
    let rest = after
        .strip_ws()
        .trim_start_matches(';')
        .trim_start_matches(is_space);
    before.chars().all(|c| is_space(c) || c == ';') && (rest.is_empty() || rest.starts_with('#'))
}

fn range_with_comment<'a>(cx: &Cx<'a>, node: Node<'a>) -> Range<'a> {
    let line = cx
        .comments_of(node)
        .first()
        .map(|comment| comment.line())
        .filter(|&line| line < node.first_line())
        .unwrap_or_else(|| node.first_line());
    let begin = cx.src.line_start(line).saturating_sub(1);
    cx.range(begin, cx.src.line_end(node.last_line()))
}

fn extract<'a>(cx: &Cx<'a>, node: Node<'a>, sclass: Node<'a>) -> Option<(Range<'a>, String)> {
    let range = range_with_comment(cx, node);
    let source = format!(
        "{}def self.{}{}",
        cx.src
            .slice(range.begin_pos(), node.loc_keyword()?.begin_pos()),
        node.method_name(),
        cx.src.slice(node.loc_name()?.end_pos(), range.end_pos())
    );
    let extra = spaces(node.column().saturating_sub(sclass.column()));
    let lines: Vec<_> = source
        .split('\n')
        .map(|line| line.strip_prefix(extra.as_str()).unwrap_or(line))
        .collect();
    let mut source = lines.join("\n");
    if source.ends_with(['\n', '\r']) {
        source.pop();
    }
    Some((range, source))
}

fn correct<'a>(cx: &Cx<'a>, fix: &mut Corrector<'a>, sclass: Node<'a>, defs: &[Node<'a>]) {
    let mut rewritten = Vec::new();
    for def in defs {
        let Some((range, source)) = extract(cx, *def, sclass) else {
            cx.abort();
            return;
        };
        fix.remove(range);
        rewritten.push(source);
    }
    let is_only_methods = sclass
        .body()
        .is_some_and(|body| body.is(Kind::Def) || body.child_nodes().all(|n| n.is(Kind::Def)));
    if is_only_methods {
        fix.remove(sclass);
        if let Some(first) = rewritten.first_mut() {
            *first = first.strip_ws().to_owned();
        }
    } else {
        fix.insert_after(sclass, "\n");
    }
    fix.insert_after(sclass, rewritten.join("\n"));
}

impl<'a> Cop<'a> for ClassMethodsDefinitions {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_self = |node: Option<Node<'_>>| node.is_some_and(|n| n.is(Kind::Self_));
        let is_def_self_style = cx.is_style("def_self");
        if node.is(Kind::Defs) {
            if !is_def_self_style && is_self(node.receiver()) {
                cx.offense(node, "Use `class << self` to define a class method.");
            }
            return;
        }
        let defs = def_nodes(node);
        if !is_def_self_style
            || !is_self(node.node(0))
            || defs.is_empty()
            || !defs
                .iter()
                .all(|def| node_visibility(*def) == "public" && is_on_own_lines(def.range()))
        {
            return;
        }
        cx.add(
            node,
            "Do not define public methods within class << self.",
            |fix| {
                let is_nested = node
                    .ancestors()
                    .any(|n| n.is(Kind::Sclass) && cx.is_ignored_node(n));
                if !is_nested {
                    correct(cx, fix, node, &defs);
                    cx.ignore_node(node);
                }
            },
        );
    }
}
