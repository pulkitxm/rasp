use crate::ast::{LocKey, Node};
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::pattern::Capture;
use crate::source::Range;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::Numblock,
        Kind::Itblock,
        Kind::Send,
        Kind::Csend,
        Kind::Block,
    ],
    methods: &[
        "present?",
        "any?",
        ">",
        "positive?",
        "!=",
        "blank?",
        "empty?",
        "none?",
        "==",
        "zero?",
    ],
    min_ruby: 31,
    autocorrect: true,
    make: |_| Box::new(ArrayIntersect),
    ..CopDef::new("Style/ArrayIntersect")
};

struct ArrayIntersect;

crate::patterns! {
    INTERSECTION_CHECK = r"
        (call
          {
            (begin (send $_ :& $_))
            (call $!nil? :intersection $_)
          }
          {:any? :empty? :none? :present? :blank?})";
    SIZE_CHECK = r"
        (call
          (call
            {
              (begin (send $_ :& $_))
              (call $!nil? :intersection $_)
            }
            {:count :length :size})
          {:> (int 0) | :positive? | :!= (int 0) | :== (int 0) | :zero?})";
    BLOCK_CHECK = r"
        {
          (block
            (call $_receiver {:any? :none?})
            (args (arg _key))
            (send $!nil? {:member? :include?} (lvar _key)))
          (numblock
            (call $_receiver {:any? :none?}) 1
            (send $!nil? {:member? :include?} (lvar :_1)))
          (itblock
            (call $_receiver {:any? :none?}) :it
            (send $!nil? {:member? :include?} (lvar :it)))
        }";
}

struct Intersection<'a> {
    receiver: Node<'a>,
    argument: Node<'a>,
    call: Node<'a>,
    is_negated: bool,
}

fn is_negated(method: &str) -> bool {
    matches!(method, "blank?" | "empty?" | "none?" | "==" | "zero?")
}

fn operands<'a>(captures: &[Capture<'a>]) -> Option<(Node<'a>, Node<'a>)> {
    captures.first()?.node().zip(captures.get(1)?.node())
}

fn call_intersection<'a>(cx: &Cx<'a>, node: Node<'a>) -> Option<Intersection<'a>> {
    if node.is_block_literal() {
        return None;
    }
    let is_active_support = node.is_method_in(&["present?", "blank?"]);
    let direct = INTERSECTION_CHECK
        .captures(node)
        .filter(|_| !is_active_support || cx.all.active_support_extensions_enabled());
    let (captures, call) = match direct {
        Some(captures) => (captures, node),
        None => (SIZE_CHECK.captures(node)?, node.receiver()?),
    };
    let (receiver, argument) = operands(&captures)?;
    let is_negated = is_negated(node.method_name());
    (!is_negated || !call.is_safe_navigation()).then_some(Intersection {
        receiver,
        argument,
        call,
        is_negated,
    })
}

fn block_intersection(node: Node<'_>) -> Option<Intersection<'_>> {
    let (receiver, argument) = operands(&BLOCK_CHECK.captures(node)?)?;
    let call = node.send_node()?;
    let is_negated = call.is_method("none?");
    let is_uncorrectable = (is_negated && call.is_safe_navigation())
        || (node.body()?.is_method("include?") && !argument.is(Kind::Array));
    (!is_uncorrectable).then_some(Intersection {
        receiver,
        argument,
        call,
        is_negated,
    })
}

fn drops_heredoc(operand: Node<'_>, node: Node<'_>) -> bool {
    operand.last_line() != node.last_line()
        && operand
            .each_node()
            .filter_map(|n| n.loc(LocKey::HeredocEnd))
            .map(Range::line)
            .any(|line| line > operand.last_line() && line <= node.last_line())
}

impl<'a> Cop<'a> for ArrayIntersect {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let found = if node.is_call() {
            call_intersection(cx, node)
        } else {
            block_intersection(node)
        };
        let Some(Intersection {
            receiver,
            argument,
            call,
            is_negated,
        }) = found
        else {
            return;
        };
        let replacement = format!(
            "{}{}{}intersect?({})",
            if is_negated { "!" } else { "" },
            receiver.source(),
            call.loc_dot().map_or("", Range::source),
            argument.source()
        );
        let message = format!("Use `{replacement}` instead of `{}`.", node.source());
        cx.add(node, message, |fix| {
            if !drops_heredoc(receiver, node) && !drops_heredoc(argument, node) {
                fix.replace(node, &replacement);
            }
        });
    }
}
