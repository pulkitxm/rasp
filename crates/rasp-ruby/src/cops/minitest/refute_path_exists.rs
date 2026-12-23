use super::path_rule::PathRule;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["refute"],
    autocorrect: true,
    make: |_| {
        Box::new(PathRule {
            preferred: "refute_path_exists",
        })
    },
    ..CopDef::new("Minitest/RefutePathExists")
};
