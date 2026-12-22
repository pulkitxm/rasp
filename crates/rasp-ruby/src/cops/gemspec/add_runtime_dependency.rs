use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["add_runtime_dependency"],
    autocorrect: true,
    ..CopDef::new("Gemspec/AddRuntimeDependency")
};
