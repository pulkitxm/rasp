use biome_js_syntax::{
    AnyJsExpression, AnyJsRoot, JsCallExpression, JsReferenceIdentifier, JsSyntaxKind,
};
use biome_package::PackageType;
use biome_rowan::{AstNode, AstNodeList};
use camino::Utf8Path;

use crate::services::project::Project;

pub(crate) fn has_module_syntax(root: &AnyJsRoot) -> bool {
    let AnyJsRoot::JsModule(module) = root else {
        return false;
    };
    module.items().iter().any(|item| {
        matches!(
            item.syntax().kind(),
            JsSyntaxKind::JS_IMPORT | JsSyntaxKind::JS_EXPORT
        )
    })
}

pub(crate) fn is_commonjs(root: &AnyJsRoot, path: &Utf8Path) -> bool {
    matches!(path.extension(), Some("js" | "jsx"))
        && matches!(root, AnyJsRoot::JsModule(_))
        && !has_module_syntax(root)
        && match type_of_package(path) {
            Some(PackageType::Module) => false,
            Some(PackageType::CommonJs) => true,
            _ => root
                .syntax()
                .descendants()
                .filter_map(JsReferenceIdentifier::cast)
                .any(|name| is_of_commonjs(&name)),
        }
}

fn is_of_commonjs(name: &JsReferenceIdentifier) -> bool {
    let Ok(token) = name.value_token() else {
        return false;
    };
    match token.text_trimmed() {
        "module" | "exports" => true,
        "require" => name
            .syntax()
            .grand_parent()
            .and_then(JsCallExpression::cast)
            .and_then(|call| call.callee().ok())
            .is_some_and(|callee| {
                matches!(callee, AnyJsExpression::JsIdentifierExpression(callee)
                    if Some(callee.syntax()) == name.syntax().parent().as_ref())
            }),
        _ => false,
    }
}

fn type_of_package(path: &Utf8Path) -> Option<PackageType> {
    Project::of(path).manifest()?.1.r#type
}
