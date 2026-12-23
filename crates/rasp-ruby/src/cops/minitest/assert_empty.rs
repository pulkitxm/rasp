use super::empty_rule::EmptyRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert"],
    autocorrect: true,
    make: |_| {
        Box::new(EmptyRule {
            preferred: "assert_empty",
        })
    },
    ..CopDef::new("Minitest/AssertEmpty")
};
