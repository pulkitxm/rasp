use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["count", "length", "size"],
    autocorrect: true,
    make: |_| Box::new(Count),
    ..CopDef::new("Performance/Count")
};

crate::patterns! {
    CANDIDATE = r"{(call (block $(call _ ${:select :filter :find_all :reject}) ...) _) (call $(call _ ${:select :filter :find_all :reject} (block_pass _)) _)}";
}

struct Count;

fn negate<'a>(fix: &mut Corrector<'a>, receiver: Node<'a>) -> Option<()> {
    if receiver.is_call() {
        let block = receiver.last_argument()?.node(0)?;
        let begin = receiver.loc_begin()?;
        let negated = if block.is(Kind::Sym) {
            format!(" {{ |element| !element.{} }}", block.sym(0)?)
        } else {
            format!(" {{ !{}.call }}", block.source())
        };
        fix.replace(begin.with_end(receiver.end_pos()), negated);
    } else {
        let body = receiver.body()?;
        let last = if body.is(Kind::Begin) {
            body.last_child().node()?
        } else {
            body
        };
        fix.replace(last, format!("!({})", last.source()));
    }
    Some(())
}

fn check<'a>(node: Node<'a>, cx: &Cx<'a>) -> Option<()> {
    let found = CANDIDATE.captures(node)?;
    let (selecting, method) = (found[0].node()?, found[1].sym());
    let receiver = node.receiver()?;
    if node.parent().is_some_and(|parent| parent.is(Kind::Block))
        || !(receiver.is_call() || receiver.body().is_some())
    {
        return None;
    }
    let (selector, dot) = (selecting.loc_selector()?, node.loc_dot()?);
    let message = format!(
        "Use `count` instead of `{method}...{}`.",
        node.method_name()
    );
    cx.add(selector.with_end(node.end_pos()), message, |fix| {
        fix.remove(with_surrounding_space(
            dot.with_end(node.end_pos()),
            Space::LEFT,
        ));
        fix.replace(selector, "count");
        if method == "reject" && negate(fix, receiver).is_none() {
            cx.abort();
        }
    });
    Some(())
}

impl<'a> Cop<'a> for Count {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        check(node, cx);
    }
}
