use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Itblock, Kind::Numblock, Kind::Block],
    autocorrect: true,
    incompatible: &["Style/TrailingCommaInArguments"],
    ..CopDef::new("Style/MapIntoArray")
};
