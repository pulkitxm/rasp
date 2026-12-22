use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["required_ruby_version="],
    ..CopDef::new("Gemspec/RequiredRubyVersion")
};
