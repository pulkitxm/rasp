use super::in_delta_rule::InDeltaRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refute_equal"],
    autocorrect: true,
    may_change_code: true,
    make: |_| {
        Box::new(InDeltaRule {
            preferred: "refute_in_delta",
        })
    },
    ..CopDef::new("Minitest/RefuteInDelta")
};
