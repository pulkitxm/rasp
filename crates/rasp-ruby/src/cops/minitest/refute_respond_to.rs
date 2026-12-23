use super::target_rule::TargetRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refute"],
    autocorrect: true,
    make: |_| {
        Box::new(TargetRule {
            targets: &["respond_to?"],
            preferred: "refute_respond_to",
            is_inverse: false,
        })
    },
    ..CopDef::new("Minitest/RefuteRespondTo")
};
