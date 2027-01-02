use biome_js_syntax::{
    AnyJsDeclarationClause, AnyJsExportClause, AnyJsExpression, AnyJsModuleItem, AnyJsRoot,
    JsCallExpression, JsReferenceIdentifier, JsSyntaxKind,
};
use biome_package::PackageType;
use biome_rowan::{AstNode, AstNodeList};
use camino::Utf8Path;

use crate::services::project::Project;

/// Tells whether an import or an export is left when the types are removed.
fn has_module_syntax(root: &AnyJsRoot) -> bool {
    let AnyJsRoot::JsModule(module) = root else {
        return false;
    };
    module.items().iter().any(|item| match item {
        AnyJsModuleItem::JsImport(import) => !import
            .import_clause()
            .is_ok_and(|clause| clause.type_token().is_some()),
        AnyJsModuleItem::JsExport(export) => !export
            .export_clause()
            .is_ok_and(|clause| is_of_types(&clause)),
        AnyJsModuleItem::AnyJsStatement(_) => false,
    })
}

fn is_of_types(clause: &AnyJsExportClause) -> bool {
    match clause {
        AnyJsExportClause::AnyJsDeclarationClause(
            AnyJsDeclarationClause::TsInterfaceDeclaration(_)
            | AnyJsDeclarationClause::TsTypeAliasDeclaration(_),
        ) => true,
        AnyJsExportClause::JsExportNamedClause(clause) => clause.type_token().is_some(),
        AnyJsExportClause::JsExportNamedFromClause(clause) => clause.type_token().is_some(),
        AnyJsExportClause::JsExportFromClause(clause) => clause.type_token().is_some(),
        _ => false,
    }
}

fn reads_import_meta(root: &AnyJsRoot) -> bool {
    root.syntax()
        .descendants()
        .any(|node| node.kind() == JsSyntaxKind::JS_IMPORT_META_EXPRESSION)
}

fn uses_commonjs(root: &AnyJsRoot) -> bool {
    root.syntax()
        .descendants()
        .filter_map(JsReferenceIdentifier::cast)
        .any(|name| is_of_commonjs(&name))
}

pub(crate) fn is_commonjs(root: &AnyJsRoot, path: &Utf8Path) -> bool {
    let is_typescript = match path.extension() {
        Some("js" | "jsx") => false,
        Some("ts" | "tsx") => true,
        _ => return false,
    };
    matches!(root, AnyJsRoot::JsModule(_))
        && !has_module_syntax(root)
        && match type_of_package(path) {
            Some(PackageType::Module) => false,
            _ if reads_import_meta(root) => false,
            Some(PackageType::CommonJs) if !is_typescript => true,
            _ => uses_commonjs(root),
        }
}

/// Tells whether one more import leaves the file what it is, a module.
pub(crate) fn takes_an_import(root: &AnyJsRoot, path: &Utf8Path) -> bool {
    let AnyJsRoot::JsModule(module) = root else {
        return false;
    };
    let is_marked = module
        .items()
        .iter()
        .any(|item| !matches!(item, AnyJsModuleItem::AnyJsStatement(_)));
    matches!(path.extension(), Some("mjs" | "mts"))
        || has_module_syntax(root)
        || (is_marked && !uses_commonjs(root))
}

/// Tells whether a file with an import can still be compiled to CommonJS,
/// where `import.meta` does not exist.
pub(crate) fn may_become_commonjs(path: &Utf8Path) -> bool {
    !matches!(path.extension(), Some("mjs" | "mts"))
        && Project::of(path)
            .manifest()
            .is_some_and(|(_, manifest)| manifest.r#type != Some(PackageType::Module))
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
