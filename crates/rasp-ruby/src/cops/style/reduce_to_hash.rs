use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::kind::Kind;
use crate::rewriter::Corrector;
use crate::source::Range;
use crate::util::{Space, with_surrounding_space};

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["each_with_object", "inject", "reduce"],
    min_ruby: 26,
    autocorrect: true,
    make: |_| Box::new(ReduceToHash),
    ..CopDef::new("Style/ReduceToHash")
};

struct ReduceToHash;

crate::patterns! {
    EACH_WITH_OBJECT = r"{
        (block
          (call _ :each_with_object (hash))
          (args (arg _elem) (arg _hash))
          (send (lvar _hash) :[]= $_key $_value))
        (numblock
          (call _ :each_with_object (hash))
          2
          (send (lvar :_2) :[]= $_key $_value))
      }";
    INJECT = r"{
        (block
          (call _ {:inject :reduce} (hash))
          (args (arg _hash) (arg _elem))
          (begin
            (send (lvar _hash) :[]= $_key $_value)
            (lvar _hash)))
        (numblock
          (call _ {:inject :reduce} (hash))
          2
          (begin
            (send (lvar :_1) :[]= $_key $_value)
            (lvar :_1)))
      }";
}

struct Reduction<'a> {
    block: Node<'a>,
    is_inject: bool,
    is_numblock: bool,
    key: Node<'a>,
    value: Node<'a>,
}

fn reduction<'a>(send: Node<'a>) -> Option<Reduction<'a>> {
    let block = send.block_node()?;
    let is_inject = send.is_method_in(&["inject", "reduce"]);
    let pattern = match (is_inject, send.is_method("each_with_object")) {
        (true, _) => &INJECT,
        (_, true) => &EACH_WITH_OBJECT,
        _ => return None,
    };
    let captures = pattern.captures(block)?;
    Some(Reduction {
        block,
        is_inject,
        is_numblock: block.is(Kind::Numblock),
        key: captures.first()?.node()?,
        value: captures.get(1)?.node()?,
    })
}

fn is_command_call(node: Node<'_>) -> bool {
    let node = node.send_node().unwrap_or(node);
    node.is_any(&[Kind::Send, Kind::Csend, Kind::Super, Kind::Yield])
        && node.has_arguments()
        && !node.is_parenthesized()
        && !node.is_operator_method()
        && !node.is_setter_method()
}

fn element_source(node: Node<'_>) -> String {
    let source = node.source();
    if is_command_call(node) || node.is_assignment() || node.is(Kind::Rescue) {
        format!("({source})")
    } else if node.is(Kind::Array) && !node.is_bracketed() {
        format!("[{source}]")
    } else {
        source.to_owned()
    }
}

fn accumulator_range(accumulator: Node<'_>) -> Range<'_> {
    let range = with_surrounding_space(accumulator, Space::LEFT);
    if range.src.char_before(range.begin_pos()) == Some(';') {
        with_surrounding_space(range.adjust(-1, 0), Space::LEFT.no_newlines())
    } else {
        range
    }
}

impl<'a> Reduction<'a> {
    fn is_correctable(&self) -> bool {
        let accumulator = match (self.is_numblock, self.is_inject) {
            (true, true) => Some("_1"),
            (true, false) => Some("_2"),
            (false, is_inject) => self
                .block
                .args_node()
                .and_then(|args| args.node(usize::from(!is_inject)))
                .and_then(|argument| argument.sym(0)),
        };
        ![self.key, self.value]
            .iter()
            .flat_map(|node| node.each_node())
            .any(|node| {
                (node.is(Kind::Lvar) && node.sym(0) == accumulator)
                    || (node.is_call() && reduction(node).is_some())
                    || (self.is_numblock && self.is_inject && node.is_heredoc())
            })
    }

    fn source(&self, node: Node<'_>) -> String {
        let source = element_source(node);
        if self.is_numblock && self.is_inject {
            source.replace("_2", "_1")
        } else {
            source
        }
    }

    fn correct(&self, fix: &mut Corrector<'a>, call: Range<'a>) -> Option<()> {
        fix.replace(call, "to_h");
        if !self.is_numblock {
            let args = self.block.args_node()?;
            let element = args.node(usize::from(self.is_inject))?;
            fix.replace(args, format!("|{}|", element.source()));
        }
        let body = self.block.body()?;
        let assignment = if body.is(Kind::Begin) {
            body.node(0)?
        } else {
            body
        };
        let pair = format!("[{}, {}]", self.source(self.key), self.source(self.value));
        fix.replace(assignment, pair);
        if body.is(Kind::Begin) {
            fix.remove(accumulator_range(body.last_child().node()?));
        }
        Some(())
    }
}

impl<'a> Cop<'a> for ReduceToHash {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        let (Some(reduction), Some(selector)) = (
            reduction(node).filter(Reduction::is_correctable),
            node.loc_selector(),
        ) else {
            return;
        };
        let message = format!("Use `to_h {{ ... }}` instead of `{}`.", node.method_name());
        cx.add(selector, message, |fix| {
            if reduction
                .correct(fix, selector.with_end(node.end_pos()))
                .is_none()
            {
                cx.abort();
            }
        });
    }
}
