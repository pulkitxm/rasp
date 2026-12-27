use super::instance_rule::InstanceRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["assert", "assert_equal"],
    autocorrect: true,
    make: |_| {
        Box::new(InstanceRule {
            preferred: "assert_instance_of",
        })
    },
    ..CopDef::new("Minitest/AssertInstanceOf")
};
