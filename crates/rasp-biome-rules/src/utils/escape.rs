use biome_js_syntax::{
    JsLiteralMemberName, JsStringLiteralExpression, JsSyntaxKind, JsSyntaxToken,
};
use biome_rowan::{AstNode, declare_node_union};

declare_node_union! {
    /// Any string literal excluding JsxString.
    pub AnyJsStringLiteral = JsStringLiteralExpression | JsLiteralMemberName
}
impl AnyJsStringLiteral {
    pub fn string_literal_token(&self) -> Option<JsSyntaxToken> {
        match self {
            Self::JsStringLiteralExpression(node) => node.value_token().ok(),
            Self::JsLiteralMemberName(node) => node
                .value()
                .ok()
                .filter(|token| token.kind() == JsSyntaxKind::JS_STRING_LITERAL),
        }
    }
}
