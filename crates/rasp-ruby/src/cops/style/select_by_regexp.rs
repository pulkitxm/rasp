use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["select", "filter", "find_all", "reject"],
    autocorrect: true,
    ..CopDef::new("Style/SelectByRegexp")
};
