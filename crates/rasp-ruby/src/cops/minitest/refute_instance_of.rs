use super::instance_rule::InstanceRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refute", "refute_equal"],
    autocorrect: true,
    make: |_| {
        Box::new(InstanceRule {
            preferred: "refute_instance_of",
        })
    },
    ..CopDef::new("Minitest/RefuteInstanceOf")
};
