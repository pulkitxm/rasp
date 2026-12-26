use super::target_rule::TargetRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert"],
    autocorrect: true,
    make: |_| {
        Box::new(TargetRule {
            targets: &["kind_of?", "is_a?"],
            preferred: "assert_kind_of",
            is_inverse: true,
        })
    },
    ..CopDef::new("Minitest/AssertKindOf")
};
