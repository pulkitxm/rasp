use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Str, Kind::Regexp],
    ..CopDef::new("Style/IpAddresses")
};
