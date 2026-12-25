use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Csend,
        Kind::Block,
    ],
    methods: &["select", "filter", "find_all", "reject"],
    autocorrect: true,
    make: |_| Box::new(PartitionInsteadOfDoubleSelect),
    ..CopDef::new("Style/PartitionInsteadOfDoubleSelect")
};

struct PartitionInsteadOfDoubleSelect;

const SELECT_METHODS: &[&str] = &["select", "filter", "find_all"];

struct Pair<'a> {
    node: Node<'a>,
    container: Node<'a>,
    sibling: Node<'a>,
    sibling_container: Node<'a>,
}

fn has_block_pass(node: Node<'_>) -> bool {
    node.last_argument()
        .is_some_and(|argument| argument.is(Kind::BlockPass))
}

fn container(node: Node<'_>) -> Option<Node<'_>> {
    let parent = node.parent()?;
    if parent.is(Kind::Begin) {
        return Some(node);
    }
    (parent.is_assignment() && parent.parent().is_some_and(|n| n.is(Kind::Begin))).then_some(parent)
}

fn candidate(container: Node<'_>) -> Option<Node<'_>> {
    let node = if container.is_assignment() {
        container.last_child().node()?
    } else {
        container
    };
    (node.is_any_block() || (node.is_call() && has_block_pass(node))).then_some(node)
}

fn is_complementary(first: Node<'_>, second: Node<'_>) -> bool {
    (first.is_method_in(SELECT_METHODS) && second.is_method("reject"))
        || (first.is_method("reject") && second.is_method_in(SELECT_METHODS))
}

fn symbol_proc_method<'a>(block: Node<'a>) -> Option<&'a str> {
    let argument = block
        .args_node()
        .filter(|args| args.child_count() == 1)?
        .node(0)
        .filter(|argument| argument.is(Kind::Arg))?;
    let body = block
        .body()
        .filter(|body| body.is(Kind::Send) && body.child_count() == 2)?;
    let receiver = body.receiver().filter(|receiver| receiver.is(Kind::Lvar))?;
    (receiver.sym(0) == argument.sym(0)).then(|| body.method_name())
}

fn is_block_pass_of(block: Node<'_>, send: Node<'_>) -> bool {
    let symbol = send
        .last_argument()
        .and_then(|argument| argument.node(0))
        .filter(|symbol| symbol.is(Kind::Sym))
        .and_then(|symbol| symbol.sym(0));
    symbol.is_some() && symbol == symbol_proc_method(block)
}

fn has_same_predicate(first: Node<'_>, second: Node<'_>) -> bool {
    match (first.is_any_block(), second.is_any_block()) {
        (true, true) => {
            first.kind() == second.kind()
                && first.args_node() == second.args_node()
                && first.body() == second.body()
        }
        (true, false) => is_block_pass_of(first, second),
        (false, true) => is_block_pass_of(second, first),
        (false, false) => first.last_argument() == second.last_argument(),
    }
}

fn is_negated_body(body: Option<Node<'_>>, other: Option<Node<'_>>) -> bool {
    body.is_some_and(|body| body.is(Kind::Send) && body.is_method("!") && body.receiver() == other)
}

fn has_negated_predicate(first: Node<'_>, second: Node<'_>) -> bool {
    first.is_any_block()
        && first.kind() == second.kind()
        && first.args_node() == second.args_node()
        && (is_negated_body(first.body(), second.body())
            || is_negated_body(second.body(), first.body()))
}

fn find_pair(node: Node<'_>) -> Option<Pair<'_>> {
    let container = container(node)?;
    let sibling_container = container.left_sibling().node()?;
    let sibling = candidate(sibling_container)?;
    let is_pair = node.receiver() == sibling.receiver()
        && ((is_complementary(node, sibling) && has_same_predicate(node, sibling))
            || (node.is_method(sibling.method_name()) && has_negated_predicate(node, sibling)));
    is_pair.then_some(Pair {
        node,
        container,
        sibling,
        sibling_container,
    })
}

impl<'a> Pair<'a> {
    fn is_sibling_selecting(&self) -> bool {
        self.sibling.is_method_in(SELECT_METHODS)
    }

    fn partition(&self) -> (bool, Node<'a>) {
        if is_complementary(self.node, self.sibling) {
            let is_sibling_first = self.is_sibling_selecting();
            let selecting = if is_sibling_first {
                self.sibling
            } else {
                self.node
            };
            return (is_sibling_first, selecting);
        }
        let is_negated = is_negated_body(self.node.body(), self.sibling.body());
        let is_sibling_first = self.node.is_method_in(SELECT_METHODS) == is_negated;
        let positive = if is_negated { self.sibling } else { self.node };
        (is_sibling_first, positive)
    }

    fn correct(&self, cx: &Cx<'a>, fix: &mut Corrector<'a>) {
        let (is_sibling_first, call) = self.partition();
        let send = call.send_node().unwrap_or(call);
        let (Some(name), Some(sibling_name), Some(selector)) = (
            self.container.sym(0),
            self.sibling_container.sym(0),
            send.loc_selector(),
        ) else {
            cx.abort();
            return;
        };
        let (first, second) = if is_sibling_first {
            (sibling_name, name)
        } else {
            (name, sibling_name)
        };
        let before = cx.range(call.begin_pos(), selector.begin_pos()).source();
        let after = cx.range(selector.end_pos(), call.end_pos()).source();
        fix.replace(
            self.sibling_container,
            format!("{first}, {second} = {before}partition{after}"),
        );
        fix.remove(with_surrounding_space(self.container, Space::LEFT));
    }
}

impl<'a> Cop<'a> for PartitionInsteadOfDoubleSelect {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let is_candidate = if node.is_any_block() {
            node.is_method_in(SELECT_METHODS) || node.is_method("reject")
        } else {
            has_block_pass(node)
        };
        let Some(pair) = is_candidate.then_some(node).and_then(find_pair) else {
            return;
        };
        let message = format!(
            "Use `partition` instead of consecutive `{}` and `{}` calls.",
            pair.sibling.method_name(),
            node.method_name()
        );
        cx.add(pair.container, message, |fix| {
            if pair.container.is(Kind::Lvasgn) && pair.sibling_container.is(Kind::Lvasgn) {
                pair.correct(cx, fix);
            }
        });
    }
}
