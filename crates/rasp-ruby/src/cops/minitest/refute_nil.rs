use super::nil_rule::NilRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refute", "refute_equal", "refute_predicate"],
    autocorrect: true,
    make: |_| {
        Box::new(NilRule {
            preferred: "refute_nil",
        })
    },
    ..CopDef::new("Minitest/RefuteNil")
};
