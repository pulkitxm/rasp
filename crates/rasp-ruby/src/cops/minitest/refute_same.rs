use super::same_rule::SameRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refute", "refute_equal"],
    autocorrect: true,
    make: |_| {
        Box::new(SameRule {
            preferred: "refute_same",
        })
    },
    ..CopDef::new("Minitest/RefuteSame")
};
