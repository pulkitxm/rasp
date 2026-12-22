use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &[
        "add_dependency",
        "add_runtime_dependency",
        "add_development_dependency",
    ],
    ..CopDef::new("Gemspec/DependencyVersion")
};
