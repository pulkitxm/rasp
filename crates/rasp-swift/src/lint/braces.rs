use crate::syntax::{
    FunctionCallExprSyntax, MultipleTrailingClosureElementSyntax, Syntax, SyntaxKind,
};

pub fn follows_its_owner(block: Syntax<'_>) -> bool {
    let Some(owner) = block.parent() else {
        return false;
    };
    match block.kind() {
        SyntaxKind::ClosureExpr => is_trailing_closure(block, owner),
        SyntaxKind::CodeBlock => owner.kind() != SyntaxKind::DeinitializerDecl,
        SyntaxKind::AccessorBlock => owner.kind() != SyntaxKind::SubscriptDecl,
        _ => true,
    }
}

fn is_trailing_closure(closure: Syntax<'_>, owner: Syntax<'_>) -> bool {
    match owner.kind() {
        SyntaxKind::FunctionCallExpr => {
            closure.index_in_parent() == FunctionCallExprSyntax::TRAILING_CLOSURE
        }
        SyntaxKind::MultipleTrailingClosureElement => {
            closure.index_in_parent() == MultipleTrailingClosureElementSyntax::CLOSURE
        }
        _ => false,
    }
}
