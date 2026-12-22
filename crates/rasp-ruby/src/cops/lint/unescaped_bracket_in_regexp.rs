use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Regexp],
    methods: &["new", "compile"],
    autocorrect: true,
    ..CopDef::new("Lint/UnescapedBracketInRegexp")
};
