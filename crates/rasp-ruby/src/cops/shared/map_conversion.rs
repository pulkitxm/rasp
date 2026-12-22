use crate::ast::Node;
use crate::kind::Kind;
use crate::source::Range;
use crate::util::{Space, with_surrounding_space};

#[must_use]
pub fn mapping_call<'a>(conversion: Node<'a>) -> Option<Node<'a>> {
    if conversion.has_arguments() || conversion.is_block_literal() {
        return None;
    }
    let receiver = conversion.receiver()?;
    let map = match receiver.send_node() {
        Some(call) if call.child_count() == 2 => call,
        None if receiver.child_count() == 3
            && receiver.first_argument().is_some_and(is_symbol_block_pass) =>
        {
            receiver
        }
        _ => return None,
    };
    (map.is_call() && map.is_method_in(&["map", "collect"])).then_some(map)
}

fn is_symbol_block_pass(argument: Node<'_>) -> bool {
    argument.is(Kind::BlockPass) && argument.node(0).is_some_and(|name| name.is(Kind::Sym))
}

#[must_use]
pub fn conversion_range<'a>(conversion: Node<'a>) -> Option<Range<'a>> {
    let range = conversion.loc_dot()?.join(conversion.loc_selector()?);
    Some(with_surrounding_space(range, Space::LEFT))
}
