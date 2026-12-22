use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["add_development_dependency", "gem"],
    ..CopDef::new("Gemspec/DevelopmentDependencies")
};
