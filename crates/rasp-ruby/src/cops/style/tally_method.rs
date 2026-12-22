use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["each_with_object", "transform_values"],
    min_ruby: 27,
    autocorrect: true,
    ..CopDef::new("Style/TallyMethod")
};
