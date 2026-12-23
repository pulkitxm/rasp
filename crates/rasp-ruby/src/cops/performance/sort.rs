use crate::ast::Node;

crate::patterns! {
    SORT = r"(block $(call _ :sort) (args (arg $_) (arg $_)) (send (lvar $_) :<=> (lvar $_)))";
    SORT_NUMBERED = r"(numblock $(call _ :sort) 2 (send (lvar ${:_1 :_2}) :<=> (lvar ${:_1 :_2})))";
}

pub(super) struct Sort<'a> {
    pub(super) send: Node<'a>,
    pub(super) is_reversed: bool,
}

impl<'a> Sort<'a> {
    pub(super) fn of(node: Node<'a>) -> Option<Self> {
        let (send, names, compared) = if let Some(found) = SORT.captures(node) {
            let names = (found[1].sym(), found[2].sym());
            (found[0].node()?, names, (found[3].sym(), found[4].sym()))
        } else {
            let found = SORT_NUMBERED.captures(node)?;
            let compared = (found[1].sym(), found[2].sym());
            (found[0].node()?, ("_1", "_2"), compared)
        };
        let is_reversed = compared == (names.1, names.0);
        (is_reversed || compared == names).then_some(Self { send, is_reversed })
    }
}
