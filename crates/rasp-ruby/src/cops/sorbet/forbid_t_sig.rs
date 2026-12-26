use super::forbidden_call::ForbiddenCall;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["extend", "include"],
    make: |_| {
        Box::new(ForbiddenCall {
            is_forbidden: |node| FORBIDDEN.matches(node),
            message: |node| format!("Do not use `{} T::Sig`.", node.method_name()),
        })
    },
    ..CopDef::new("Sorbet/ForbidTSig")
};

crate::patterns! {
    FORBIDDEN = r"(send _ {:extend :include} (const (const {nil? cbase} :T) :Sig))";
}
