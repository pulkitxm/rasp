use super::target_rule::TargetRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refute"],
    autocorrect: true,
    make: |_| {
        Box::new(TargetRule {
            targets: &["kind_of?", "is_a?"],
            preferred: "refute_kind_of",
            is_inverse: true,
        })
    },
    ..CopDef::new("Minitest/RefuteKindOf")
};
