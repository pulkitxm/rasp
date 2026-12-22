use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["eval", "class_eval", "module_eval", "instance_eval"],
    ..CopDef::new("Style/DocumentDynamicEvalDefinition")
};
