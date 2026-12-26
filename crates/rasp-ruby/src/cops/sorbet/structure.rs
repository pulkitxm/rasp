use crate::ast::Node;

crate::patterns! {
    STRUCTURE = r"(const (const {nil? cbase} :T) {:Struct :ImmutableStruct :InexactStruct})";
}

pub(super) fn is_structure(superclass: Node<'_>) -> bool {
    STRUCTURE.matches(superclass)
}
