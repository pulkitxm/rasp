use crate::ast::Node;
use crate::cop::{Cop, CopDef, Cx};
use crate::cops::shared::regexp_captures::regexp_captures;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[
        Kind::NthRef,
        Kind::When,
        Kind::InPattern,
        Kind::MatchWithLvasgn,
    ],
    after: &[Kind::Send, Kind::Csend],
    methods: &[
        "=~",
        "===",
        "match",
        "grep",
        "gsub",
        "gsub!",
        "sub",
        "sub!",
        "[]",
        "slice",
        "slice!",
        "index",
        "rindex",
        "scan",
        "partition",
        "rpartition",
        "start_with?",
        "end_with?",
    ],
    make: |_| Box::new(OutOfRangeRegexpRef { valid: Some(0) }),
    ..CopDef::new("Lint/OutOfRangeRegexpRef")
};

struct OutOfRangeRegexpRef {
    valid: Option<usize>,
}

fn capture_count(regexp: Node<'_>) -> Option<usize> {
    if regexp.is_interpolation() {
        return None;
    }
    let captures = regexp_captures(regexp);
    Some(if captures.named > 0 {
        captures.named
    } else {
        captures.numbered
    })
}

fn is_regexp(node: Node<'_>) -> bool {
    node.is(Kind::Regexp)
}

fn check_reference<'a>(cx: &Cx<'a>, node: Node<'a>, valid: usize) {
    let Some(reference) = node.child(0).int() else {
        return;
    };
    if usize::try_from(reference).is_ok_and(|reference| reference <= valid) {
        return;
    }
    let count = if valid == 0 {
        "no".to_owned()
    } else {
        valid.to_string()
    };
    let group = if valid == 1 { "group" } else { "groups" };
    cx.offense(
        node,
        format!("${reference} is out of range ({count} regexp capture {group} detected)."),
    );
}

impl<'a> Cop<'a> for OutOfRangeRegexpRef {
    fn on_node(&mut self, node: Node<'a>, cx: &Cx<'a>) {
        match node.kind() {
            Kind::NthRef => {
                if let Some(valid) = self.valid {
                    check_reference(cx, node, valid);
                }
            }
            Kind::When => {
                self.valid = node
                    .conditions()
                    .into_iter()
                    .filter(|condition| is_regexp(*condition))
                    .filter_map(capture_count)
                    .max();
            }
            Kind::InPattern => {
                self.valid = node.node(0).and_then(|pattern| {
                    if is_regexp(pattern) {
                        capture_count(pattern)
                    } else {
                        pattern
                            .descendants_of(&[Kind::Regexp])
                            .filter_map(capture_count)
                            .max()
                    }
                });
            }
            _ => self.valid = node.node(0).and_then(capture_count).or(self.valid),
        }
    }

    fn after_node(&mut self, node: Node<'a>, _cx: &Cx<'a>) {
        let argument = node.first_argument();
        let receiver = node.receiver().filter(|receiver| is_regexp(*receiver));
        if receiver.is_none()
            && argument
                .is_some_and(|argument| argument.is_basic_literal() && !argument.is(Kind::Str))
        {
            return;
        }
        self.valid = argument
            .filter(|argument| is_regexp(*argument) && !node.is_method("==="))
            .or(receiver)
            .and_then(capture_count);
    }
}
