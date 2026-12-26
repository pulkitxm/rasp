use super::forbidden_call::ForbiddenCall;
use crate::cop::CopDef;
use crate::kind::Kind;

pub static COP: CopDef = CopDef {
    kinds: &[Kind::Send],
    methods: &["mixes_in_class_methods"],
    make: |_| {
        Box::new(ForbiddenCall {
            is_forbidden: |node| FORBIDDEN.matches(node),
            message: |_| {
                "Do not use `mixes_in_class_methods`, use `extend ActiveSupport::Concern` instead."
                    .to_owned()
            },
        })
    },
    ..CopDef::new("Sorbet/ForbidMixesInClassMethods")
};

crate::patterns! {
    FORBIDDEN = r"(send {self nil? (const (const {nil? cbase} :T) :Helpers)} :mixes_in_class_methods ...)";
}
