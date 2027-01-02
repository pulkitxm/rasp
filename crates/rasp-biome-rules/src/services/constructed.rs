use biome_js_syntax::{
    AnyJsExpression, AnyJsRoot, JsCallExpression, JsExtendsClause, JsFunctionExpression,
    JsInstanceofExpression, JsNewExpression, JsSyntaxKind, JsSyntaxNode, JsSyntaxToken,
};
use biome_rowan::{AstNode, AstSeparatedList, TokenText};
use rustc_hash::FxHashSet;

#[derive(Default)]
pub struct Constructed {
    made: FxHashSet<TokenText>,
    extended: FxHashSet<TokenText>,
}

impl Constructed {
    pub(crate) fn in_file(root: &AnyJsRoot) -> Self {
        let (mut made, mut extended) = (FxHashSet::default(), FxHashSet::default());
        for node in root.syntax().descendants() {
            match node.kind() {
                JsSyntaxKind::JS_NEW_EXPRESSION => {
                    let callee = JsNewExpression::cast(node).and_then(|new| new.callee().ok());
                    made.extend(callee.and_then(|callee| last_name(callee.syntax())));
                }
                JsSyntaxKind::JS_EXTENDS_CLAUSE => {
                    let parent = JsExtendsClause::cast(node).and_then(|it| it.super_class().ok());
                    extended.extend(parent.and_then(|parent| last_name(parent.syntax())));
                }
                JsSyntaxKind::JS_INSTANCEOF_EXPRESSION => {
                    let right = JsInstanceofExpression::cast(node).and_then(|it| it.right().ok());
                    made.extend(right.and_then(|right| last_name(right.syntax())));
                }
                JsSyntaxKind::JS_STATIC_MEMBER_EXPRESSION
                | JsSyntaxKind::JS_STATIC_MEMBER_ASSIGNMENT => {
                    let is_prototype =
                        name_at_end(&node).is_some_and(|name| name.text_trimmed() == "prototype");
                    if is_prototype {
                        made.extend(node.first_child().and_then(|object| last_name(&object)));
                    }
                }
                JsSyntaxKind::JS_CALL_EXPRESSION => extended.extend(inherited(node)),
                _ => {}
            }
        }
        Self { made, extended }
    }

    pub(crate) fn makes(&self, name: &JsSyntaxToken) -> bool {
        self.made.contains(&name.token_text_trimmed())
    }

    pub(crate) fn holds(&self, function: &JsFunctionExpression) -> bool {
        let is_known = |name| self.made.contains(name) || self.extended.contains(name);
        !(self.made.is_empty() && self.extended.is_empty())
            && names_of(function.syntax()).iter().any(is_known)
    }
}

fn inherited(call: JsSyntaxNode) -> Vec<TokenText> {
    let Some(call) = JsCallExpression::cast(call) else {
        return Vec::new();
    };
    let is_inherits = call
        .callee()
        .ok()
        .and_then(|callee| last_name(callee.syntax()))
        .is_some_and(|name| matches!(name.text(), "inherits" | "__extends" | "construct"));
    if !is_inherits {
        return Vec::new();
    }
    let Ok(arguments) = call.arguments() else {
        return Vec::new();
    };
    arguments
        .args()
        .iter()
        .filter_map(|argument| last_name(argument.ok()?.syntax()))
        .collect()
}

pub(crate) fn names_of(function: &JsSyntaxNode) -> Vec<TokenText> {
    let mut names = Vec::new();
    let mut at = function.clone();
    while let Some(parent) = at.parent() {
        match parent.kind() {
            JsSyntaxKind::JS_PARENTHESIZED_EXPRESSION
            | JsSyntaxKind::JS_LOGICAL_EXPRESSION
            | JsSyntaxKind::JS_CONDITIONAL_EXPRESSION
            | JsSyntaxKind::TS_AS_EXPRESSION
            | JsSyntaxKind::TS_SATISFIES_EXPRESSION
            | JsSyntaxKind::JS_INITIALIZER_CLAUSE => {}
            JsSyntaxKind::JS_ASSIGNMENT_EXPRESSION => {
                names.extend(parent.first_child().and_then(|left| last_name(&left)));
            }
            JsSyntaxKind::JS_VARIABLE_DECLARATOR | JsSyntaxKind::JS_PROPERTY_OBJECT_MEMBER => {
                names.extend(parent.first_child().and_then(|left| last_name(&left)));
                break;
            }
            _ => break,
        }
        at = parent;
    }
    names
}

fn last_name(node: &JsSyntaxNode) -> Option<TokenText> {
    let node = AnyJsExpression::cast_ref(node)
        .map_or_else(|| node.clone(), |it| it.omit_parentheses().into_syntax());
    let name = name_at_end(&node)?;
    matches!(
        name.kind(),
        JsSyntaxKind::IDENT | JsSyntaxKind::JS_STRING_LITERAL
    )
    .then(|| name.token_text_trimmed())
}

fn name_at_end(node: &JsSyntaxNode) -> Option<JsSyntaxToken> {
    matches!(
        node.kind(),
        JsSyntaxKind::JS_IDENTIFIER_EXPRESSION
            | JsSyntaxKind::JS_IDENTIFIER_BINDING
            | JsSyntaxKind::JS_IDENTIFIER_ASSIGNMENT
            | JsSyntaxKind::JS_STATIC_MEMBER_EXPRESSION
            | JsSyntaxKind::JS_STATIC_MEMBER_ASSIGNMENT
            | JsSyntaxKind::JS_LITERAL_MEMBER_NAME
    )
    .then(|| node.last_token())
    .flatten()
}
