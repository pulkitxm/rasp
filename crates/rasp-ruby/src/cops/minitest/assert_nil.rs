use super::nil_rule::NilRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert", "assert_equal", "assert_predicate"],
    autocorrect: true,
    make: |_| {
        Box::new(NilRule {
            preferred: "assert_nil",
        })
    },
    ..CopDef::new("Minitest/AssertNil")
};
