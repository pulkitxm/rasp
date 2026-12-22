use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Rescue],
    methods: &["raise", "fail"],
    autocorrect: true,
    ..CopDef::new("Style/SignalException")
};
