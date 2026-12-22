use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    ported: false,
    kinds: &[Kind::Send],
    methods: &["attr_reader", "attr_writer", "attr_accessor", "attr"],
    autocorrect: true,
    incompatible: &["Style/MethodCallWithArgsParentheses"],
    ..CopDef::new("Lint/TrailingCommaInAttributeDeclaration")
};
