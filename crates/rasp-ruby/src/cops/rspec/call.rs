use crate::ast::Node;
use crate::cops::rspec::language::is_rspec;
use crate::kind::Kind;
use crate::source::Range;

#[must_use]
pub fn is_own(node: Node<'_>, names: &[&str]) -> bool {
    node.is(Kind::Send) && node.receiver().is_none() && node.is_method_in(names)
}

#[must_use]
pub fn mentions(node: Node<'_>, names: &[&str]) -> bool {
    node.each_node().any(|inner| is_own(inner, names))
}

#[must_use]
pub fn only_argument(node: Node<'_>) -> Option<Node<'_>> {
    match node.arguments()[..] {
        [argument] => Some(argument),
        _ => None,
    }
}

#[must_use]
pub fn is_int(node: Node<'_>, value: i128) -> bool {
    node.is(Kind::Int) && node.child(0).int() == Some(value)
}

#[must_use]
pub fn range_from_dot(call: Node<'_>) -> Option<Range<'_>> {
    Some(call.loc_dot()?.with_end(call.end_pos()))
}

#[must_use]
pub fn arguments_range(call: Node<'_>) -> Option<Range<'_>> {
    Some(call.loc_selector()?.end().with_end(call.end_pos()))
}

#[must_use]
pub fn block_range(call: Node<'_>) -> Option<Range<'_>> {
    let block = call.parent().filter(|parent| parent.is(Kind::Block))?;
    Some(call.range().end().with_end(block.end_pos()))
}

#[must_use]
pub fn is_chainable(node: Node<'_>) -> bool {
    match node.kind() {
        Kind::Send | Kind::Csend => {
            node.is_method("[]")
                || node.is_parenthesized()
                || (!node.has_arguments()
                    && (node.receiver().is_none() || node.loc_dot().is_some()))
        }
        Kind::Begin => node.is_parenthesized(),
        Kind::Hash => node.is_braces(),
        kind => matches!(
            kind,
            Kind::Block
                | Kind::Numblock
                | Kind::Itblock
                | Kind::Nil
                | Kind::True
                | Kind::False
                | Kind::Int
                | Kind::Float
                | Kind::Regexp
                | Kind::Const
                | Kind::Lvar
                | Kind::Ivar
                | Kind::Gvar
                | Kind::Cvar
                | Kind::Self_
                | Kind::Array
                | Kind::Str
                | Kind::Dstr
                | Kind::Xstr
                | Kind::Sym
        ),
    }
}

#[must_use]
pub fn has_heredoc(node: Node<'_>) -> bool {
    node.each_node()
        .any(|inner| inner.is_any_str() && inner.is_heredoc())
}

#[must_use]
pub fn is_static_call(node: Node<'_>, names: &[&str]) -> bool {
    node.is(Kind::Send) && is_rspec(node.receiver()) && node.is_method_in(names)
}

#[must_use]
pub fn is_compared(call: Node<'_>) -> bool {
    !call.has_arguments()
        && call.parent().is_some_and(|parent| {
            parent.is_operator_method() && parent.receiver().is_some_and(|first| first.same(call))
        })
}

const STUB: &[&str] = &["receive"];

#[must_use]
pub fn has_stub(node: Node<'_>) -> bool {
    mentions(node, STUB)
}

#[must_use]
pub fn ends_with_stub(mut call: Node<'_>) -> bool {
    loop {
        if is_own(call, STUB) {
            return true;
        }
        let receiver = call.receiver().filter(|receiver| has_stub(*receiver));
        let argument = call.last_argument().filter(|_| !call.is_parenthesized());
        match receiver.or(argument) {
            Some(inner) if call.is_call() => call = inner,
            _ => return false,
        }
    }
}

const QUALIFIERS: &[&str] = &[
    "at_least", "at_most", "exactly", "once", "ordered", "thrice", "time", "times", "twice", "with",
];

#[must_use]
pub fn is_plain_stub(mut call: Node<'_>) -> bool {
    while !is_own(call, STUB) {
        let receiver = call.receiver().filter(|receiver| has_stub(*receiver));
        let next = match receiver {
            Some(_) if call.is_method_in(QUALIFIERS) => receiver,
            None if call.is_method("to") => call.last_argument(),
            _ => None,
        };
        let Some(inner) = next else {
            return false;
        };
        call = inner;
    }
    !call.has_block_argument()
}

#[must_use]
pub fn is_never_called(stub: Node<'_>) -> bool {
    let mut outer = stub.ancestors().take_while(|outer| outer.is_call());
    outer.any(|call| call.is_method_in(&["never", "not_to", "to_not"]))
}
