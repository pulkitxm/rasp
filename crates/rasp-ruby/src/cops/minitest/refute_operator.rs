use super::last_match::LastMatch;
use super::operator_rule::OperatorRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refute"],
    autocorrect: true,
    make: |_| {
        Box::new(OperatorRule {
            preferred: "refute_operator",
            last_match: LastMatch::default(),
        })
    },
    ..CopDef::new("Minitest/RefuteOperator")
};
