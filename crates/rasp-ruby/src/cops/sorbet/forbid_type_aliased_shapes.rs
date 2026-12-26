use super::forbidden_call::ForbiddenCall;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Block],
    make: |_| {
        Box::new(ForbiddenCall {
            is_forbidden: |node| FORBIDDEN.matches(node),
            message: |_| {
                "Type aliases shouldn't contain shapes because of significant performance overhead"
                    .to_owned()
            },
        })
    },
    ..CopDef::new("Sorbet/ForbidTypeAliasedShapes")
};

crate::patterns! {
    FORBIDDEN = r"(block (send (const {nil? cbase} :T) :type_alias) (args) `hash)";
}
