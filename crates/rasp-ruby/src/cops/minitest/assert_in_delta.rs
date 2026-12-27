use super::in_delta_rule::InDeltaRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert_equal"],
    autocorrect: true,
    may_change_code: true,
    make: |_| {
        Box::new(InDeltaRule {
            preferred: "assert_in_delta",
        })
    },
    ..CopDef::new("Minitest/AssertInDelta")
};
