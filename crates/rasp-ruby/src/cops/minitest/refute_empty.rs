use super::empty_rule::EmptyRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refute"],
    autocorrect: true,
    make: |_| {
        Box::new(EmptyRule {
            preferred: "refute_empty",
        })
    },
    ..CopDef::new("Minitest/RefuteEmpty")
};
