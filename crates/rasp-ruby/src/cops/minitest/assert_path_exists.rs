use super::path_rule::PathRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert"],
    autocorrect: true,
    make: |_| {
        Box::new(PathRule {
            preferred: "assert_path_exists",
        })
    },
    ..CopDef::new("Minitest/AssertPathExists")
};
