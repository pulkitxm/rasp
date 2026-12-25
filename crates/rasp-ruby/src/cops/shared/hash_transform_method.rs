use crate::ast::{Child, Node};
use crate::cop::Cx;
use crate::kind::Kind;
use crate::pattern::{Capture, Param, Pattern};
use crate::rewriter::Corrector;

crate::patterns! {
    HASH_RECEIVER = r"{(hash ...)
         (send _ {:to_h :to_hash :merge :merge! :update :invert :except :tally} ...)
         (any_block (send _ {:group_by :to_h :tally :transform_keys :transform_keys!
                             :transform_values :transform_values!}) ...)
         (any_block (send _ :each_with_object (hash)) ...)}";
}

pub struct HashTransform {
    pub method: &'static str,
    pub each_with_object: &'static Pattern,
    pub hash_brackets_map: &'static Pattern,
    pub map_to_h: &'static Pattern,
    pub to_h: &'static Pattern,
    pub captures: for<'a> fn(&[Capture<'a>]) -> Option<Transformation<'a>>,
}

#[derive(Clone, Copy, Debug)]
pub struct Transformation<'a> {
    pub argument: &'a str,
    pub body: Node<'a>,
    pub unchanged: Node<'a>,
}

struct Correction<'a> {
    block: Node<'a>,
    leading: usize,
    trailing: usize,
}

fn is_hash_receiver<'a>(_: &str, element: Child<'a>, _: &[Param<'a>]) -> bool {
    element
        .node()
        .is_some_and(|node| HASH_RECEIVER.matches(node))
}

fn is_handled(found: Transformation<'_>) -> bool {
    let is_noop = found.body.is(Kind::Lvar) && found.body.sym(0) == Some(found.argument);
    !is_noop
        && !found.body.descendants().any(|node| node == found.unchanged)
        && found
            .body
            .descendants()
            .any(|node| node.is(Kind::Lvar) && node.source() == found.argument)
        && !found.body.is(Kind::Splat)
}

fn map_to_h_correction(node: Node<'_>) -> Option<Correction<'_>> {
    let block = node.node(0)?;
    let is_block_call = node
        .parent()
        .is_some_and(|parent| parent.is(Kind::Block) && parent.send_node() == Some(node));
    Some(Correction {
        block,
        leading: 0,
        trailing: if is_block_call {
            0
        } else {
            node.end_pos() - block.end_pos()
        },
    })
}

impl HashTransform {
    pub fn check<'a>(&'static self, cx: &Cx<'a>, node: Node<'a>) {
        if node.is(Kind::Block) {
            let whole = Correction {
                block: node,
                leading: 0,
                trailing: 0,
            };
            if let Some(found) = self.find(self.each_with_object, node) {
                self.handle(cx, node, found, "each_with_object", &whole);
            } else if cx.ruby >= 26
                && let Some(found) = self.find(self.to_h, node)
            {
                self.handle(cx, node, found, "to_h {...}", &whole);
            }
            return;
        }
        if node.is(Kind::Send)
            && let Some(found) = self.find(self.hash_brackets_map, node)
            && let Some(block) = node.last_child().node()
        {
            let correction = Correction {
                block,
                leading: "Hash[".len(),
                trailing: "]".len(),
            };
            self.handle(cx, node, found, "Hash[_.map {...}]", &correction);
        }
        if let Some(found) = self.find(self.map_to_h, node)
            && let Some(correction) = map_to_h_correction(node)
        {
            self.handle(cx, node, found, "map {...}.to_h", &correction);
        }
    }

    fn find<'a>(&self, pattern: &'static Pattern, node: Node<'a>) -> Option<Transformation<'a>> {
        (self.captures)(&pattern.matches_with(node, &is_hash_receiver, &[])?)
    }

    fn handle<'a>(
        &self,
        cx: &Cx<'a>,
        node: Node<'a>,
        found: Transformation<'a>,
        description: &str,
        correction: &Correction<'a>,
    ) {
        if is_handled(found) {
            let message = format!("Prefer `{}` over `{description}`.", self.method);
            cx.add(node, message, |fix| {
                self.correct(fix, node, found, correction);
            });
        }
    }

    fn correct<'a>(
        &self,
        fix: &mut Corrector<'a>,
        node: Node<'a>,
        found: Transformation<'a>,
        correction: &Correction<'a>,
    ) {
        fix.remove_leading(node, correction.leading);
        fix.remove_trailing(node, correction.trailing);
        let send = correction.block.send_node();
        if let Some(selector) = send.and_then(Node::loc_selector) {
            let range = send
                .and_then(Node::loc_end)
                .map_or(selector, |end| selector.join(end));
            fix.replace(range, self.method);
        }
        if let Some(arguments) = correction.block.args_node() {
            fix.replace(arguments, format!("|{}|", found.argument));
        }
        if let Some(body) = correction.block.body() {
            let source = found.body.source();
            if found.body.is(Kind::Hash) && !found.body.is_braces() {
                fix.replace(body, format!("{{ {source} }}"));
            } else {
                fix.replace(body, source);
            }
        }
    }
}
