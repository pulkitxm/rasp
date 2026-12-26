use super::forbidden_call::ForbiddenCall;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send, Kind::Csend],
    methods: &["assert_type!"],
    make: |_| {
        Box::new(ForbiddenCall {
            is_forbidden: |node| FORBIDDEN.matches(node),
            message: |_| "Do not use `T.assert_type!`.".to_owned(),
        })
    },
    ..CopDef::new("Sorbet/ForbidTAssertType")
};

crate::patterns! {
    FORBIDDEN = r"(call (const {nil? cbase} :T) :assert_type! ...)";
}
