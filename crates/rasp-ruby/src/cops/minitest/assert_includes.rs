use super::target_rule::TargetRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert"],
    autocorrect: true,
    make: |_| {
        Box::new(TargetRule {
            targets: &["include?", "member?"],
            preferred: "assert_includes",
            is_inverse: false,
        })
    },
    ..CopDef::new("Minitest/AssertIncludes")
};
