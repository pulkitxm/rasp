use super::exploration::{BLOCK_MATCHERS, VALUE_MATCHERS};
use super::preference::loses_comment;
use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::performance::LOOPS;
use crate::cops::shared::reparse::is_correction_parsable;
use crate::kind::Kind;
use crate::rewriter::Corrector;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    autocorrect: true,
    make: |cx| {
        Box::new(GlobalExpectations {
            is_any: cx.is_style("any"),
            preferred: if cx.is_style("any") { "_" } else { cx.style() },
        })
    },
    ..CopDef::new("Minitest/GlobalExpectations")
};

struct GlobalExpectations<'a> {
    is_any: bool,
    preferred: &'a str,
}

crate::patterns! {
    WRAPPED = r"{(block $(send nil? {:_ :expect :value}) _ _) $(send nil? {:_ :expect :value} _)}";
}

const SPEC_BLOCKS: &[&str] = &["after", "before", "it", "let", "specify", "subject"];

fn is_run_by_spec(node: Node<'_>) -> bool {
    for outer in node.ancestors() {
        if outer.is_any_block() {
            if outer.receiver().is_none() && outer.is_method_in(SPEC_BLOCKS) {
                return true;
            }
            if !outer.is_method_in(LOOPS) {
                return false;
            }
        } else if outer.is_any_def() || outer.is_any(&[Kind::Class, Kind::Module, Kind::Sclass]) {
            return false;
        }
    }
    false
}

fn called_body<'a>(function: Node<'a>) -> Option<Node<'a>> {
    let body = function.body().filter(|_| function.is(Kind::Block))?;
    let leaves = body.each_node().any(|node| {
        node.is_heredoc() || node.is_any(&[Kind::Return, Kind::Next, Kind::Break, Kind::Redo])
    });
    let is_plain = function.receiver().is_none() && function.arguments().is_empty();
    (is_plain && !leaves).then_some(body)
}

impl GlobalExpectations<'_> {
    fn check<'a>(&self, node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        let is_block_matcher = node.is_method_in(BLOCK_MATCHERS);
        if !is_block_matcher && !node.is_method_in(VALUE_MATCHERS) {
            return None;
        }
        let receiver = node.receiver()?;
        if let Some(found) = WRAPPED.captures(receiver) {
            return self.check_wrapped(receiver, found.iter().find_map(|call| call.node())?, cx);
        }
        let preferred = self.preferred;
        if !is_block_matcher {
            let message = format!("Use `{preferred}({})` instead.", receiver.source());
            cx.add(receiver, message, |fix| {
                if !cx.keeps_code() || is_run_by_spec(node) {
                    fix.wrap(receiver, format!("{preferred}("), ")");
                }
            });
            return Some(());
        }
        let is_lambda = receiver.is_lambda();
        let body = if is_lambda {
            receiver.body()?
        } else {
            receiver
        };
        let block = format!("{preferred} {{ {} }}", body.source());
        let correct = |fix: &mut Corrector<'a>| fix.replace(receiver, &block);
        let is_equivalent = is_lambda
            && (!cx.keeps_code() || is_run_by_spec(node))
            && called_body(receiver).is_some()
            && !loses_comment(cx, receiver.range(), Some(body.range()));
        cx.add(receiver, format!("Use `{block}` instead."), |fix| {
            if is_equivalent && is_correction_parsable(cx, correct) {
                correct(fix);
            }
        });
        Some(())
    }

    fn check_wrapped<'a>(&self, receiver: Node<'a>, call: Node<'a>, cx: &Cx<'a>) -> Option<()> {
        if self.is_any || call.is_method(self.preferred) {
            return None;
        }
        let selector = call.loc_selector()?;
        let message = format!("Use `{}` instead.", self.preferred);
        cx.add(receiver, message, |fix| {
            fix.replace(selector, self.preferred);
        });
        Some(())
    }
}

impl<'a> Cop<'a> for GlobalExpectations<'_> {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        self.check(node, cx);
    }
}
