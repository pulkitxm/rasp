use super::same_rule::SameRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert", "assert_equal"],
    autocorrect: true,
    make: |_| {
        Box::new(SameRule {
            preferred: "assert_same",
        })
    },
    ..CopDef::new("Minitest/AssertSame")
};
