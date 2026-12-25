use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::variables::capture_names;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Numblock, Kind::Itblock, Kind::Block],
    min_ruby: 34,
    autocorrect: true,
    incompatible: &["Style/Lambda", "Style/StabbyLambdaParentheses"],
    make: |_| Box::new(ItBlockParameter { definitions: None }),
    ..CopDef::new("Style/ItBlockParameter")
};

struct ItBlockParameter<'a> {
    definitions: Option<Vec<Node<'a>>>,
}

const MSG_USE: &str = "Use `it` block parameter.";
const MSG_AVOID: &str = "Avoid using `it` block parameter.";
const MSG_AVOID_MULTILINE: &str = "Avoid using `it` block parameter for multi-line blocks.";

fn definitions<'a>(root: Node<'a>, name: &str) -> impl Iterator<Item = Node<'a>> {
    root.each_node().filter(move |node| match node.kind() {
        Kind::Lvasgn | Kind::MatchVar => node.sym(0) == Some(name),
        Kind::MatchWithLvasgn => node
            .node(0)
            .is_some_and(|regexp| capture_names(regexp).contains(&name)),
        _ => false,
    })
}

fn nearest_scope<'a>(node: Node<'a>) -> Option<Node<'a>> {
    node.ancestor_of(&[
        Kind::Def,
        Kind::Defs,
        Kind::Class,
        Kind::Module,
        Kind::Sclass,
    ])
}

fn is_same_scope(scope: Option<Node<'_>>, other: Option<Node<'_>>) -> bool {
    scope.map(Node::id) == other.map(Node::id)
}

fn is_it_argument_in_scope<'a>(node: Node<'a>, scope: Option<Node<'a>>) -> bool {
    node.ancestors()
        .filter(|owner| owner.is(Kind::Block) && is_same_scope(nearest_scope(*owner), scope))
        .chain(scope.filter(|scope| scope.is_any_def()))
        .any(|owner| {
            owner
                .argument_list()
                .iter()
                .any(|argument| argument.sym(0) == Some("it"))
        })
}

fn inner_block_ranges<'a>(body: Node<'a>) -> Vec<Range<'a>> {
    body.each_node()
        .filter(|node| node.is_any_block())
        .filter_map(|block| Some(block.loc_begin()?.join(block.loc_end()?)))
        .collect()
}

fn block_variables<'a>(body: Node<'a>, name: &str) -> impl Iterator<Item = Node<'a>> {
    body.descendants()
        .filter(move |node| node.is(Kind::Lvar) && node.source() == name)
}

fn is_name_kept(body: Node<'_>, name: &str) -> bool {
    let ranges = inner_block_ranges(body);
    block_variables(body, name)
        .any(|variable| ranges.iter().any(|range| range.contains(variable.range())))
        || definitions(body, name).next().is_some()
}

fn replace_with_it<'a>(fix: &mut Corrector<'a>, variable: Node<'a>) {
    let operator = variable
        .parent()
        .filter(|parent| parent.is(Kind::Pair) && parent.is_value_omission())
        .and_then(Node::loc_operator);
    match operator {
        Some(operator) => fix.replace(operator, ": it"),
        None => fix.replace(variable, "it"),
    }
}

impl<'a> ItBlockParameter<'a> {
    fn is_it_variable_in_scope(&mut self, cx: &Cx<'a>, node: Node<'a>) -> bool {
        let scope = nearest_scope(node);
        is_it_argument_in_scope(node, scope)
            || self
                .definitions
                .get_or_insert_with(|| {
                    cx.root
                        .into_iter()
                        .flat_map(|root| definitions(root, "it"))
                        .collect()
                })
                .iter()
                .any(|definition| {
                    is_same_scope(nearest_scope(*definition), scope)
                        && (definition.begin_pos() < node.begin_pos()
                            || node.range().contains(definition.range()))
                })
    }

    fn variables(&mut self, cx: &Cx<'a>, node: Node<'a>, name: &str) -> Vec<Node<'a>> {
        let Some(body) = node.body() else {
            return Vec::new();
        };
        if self.is_it_variable_in_scope(cx, node) {
            return Vec::new();
        }
        let ranges = inner_block_ranges(body);
        block_variables(body, name)
            .filter(|variable| !ranges.iter().any(|range| range.contains(variable.range())))
            .collect()
    }

    fn check_block(&mut self, cx: &Cx<'a>, node: Node<'a>) {
        let [argument] = *node.arguments() else {
            return;
        };
        let name = argument.source();
        if !argument.is(Kind::Arg) || node.body().is_some_and(|body| is_name_kept(body, name)) {
            return;
        }
        for variable in self.variables(cx, node, name) {
            cx.add(variable, MSG_USE, |fix| {
                if let Some(arguments) = node.args_node() {
                    fix.remove(arguments);
                }
                replace_with_it(fix, variable);
            });
        }
    }

    fn check_numblock(&mut self, cx: &Cx<'a>, node: Node<'a>) {
        if node.child(1).int() != Some(1) {
            return;
        }
        for variable in self.variables(cx, node, "_1") {
            cx.add(variable, MSG_USE, |fix| fix.replace(variable, "it"));
        }
    }
}

impl<'a> Cop<'a> for ItBlockParameter<'a> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match (node.kind(), cx.style()) {
            (Kind::Block, "always") => self.check_block(cx, node),
            (Kind::Numblock, style) if style != "disallow" => self.check_numblock(cx, node),
            (Kind::Itblock, "allow_single_line") if node.is_multiline() => {
                cx.offense(node, MSG_AVOID_MULTILINE);
            }
            (Kind::Itblock, "disallow") => {
                for variable in self.variables(cx, node, "it") {
                    cx.offense(variable, MSG_AVOID);
                }
            }
            _ => {}
        }
    }
}
