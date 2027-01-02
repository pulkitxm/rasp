use biome_js_syntax::{
    AnyJsRoot, JsCallExpression, JsImportDefaultClause, JsReferenceIdentifier,
    JsStaticMemberExpression, JsSyntaxKind, JsSyntaxNode,
};
use biome_rowan::{AstNode, Direction, TextRange};
use camino::Utf8Path;
use serde_json::Value;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModuleKind {
    EsModule,
    CommonJs,
    Unknown,
}

#[derive(Default)]
pub struct KindOfFile {
    kind: OnceLock<ModuleKind>,
    first_process: OnceLock<Option<TextRange>>,
}

impl KindOfFile {
    pub(crate) fn kind(file: Option<&Self>, root: &AnyJsRoot, path: &Utf8Path) -> ModuleKind {
        let find = || module_kind(root, path);
        file.map_or_else(find, |file| *file.kind.get_or_init(find))
    }

    pub(crate) fn first_process(
        file: Option<&Self>,
        find: impl Fn() -> Option<TextRange>,
    ) -> Option<TextRange> {
        file.map_or_else(&find, |file| *file.first_process.get_or_init(&find))
    }
}

fn module_kind(root: &AnyJsRoot, path: &Utf8Path) -> ModuleKind {
    match path.extension() {
        Some("mjs" | "mts") => return ModuleKind::EsModule,
        Some("cjs" | "cts") => return ModuleKind::CommonJs,
        _ => {}
    }
    let has_module_syntax = has_module_syntax(root);
    if !has_module_syntax && uses_commonjs(root) {
        return ModuleKind::CommonJs;
    }
    let is_typescript = path
        .extension()
        .is_some_and(|extension| extension.starts_with("ts"));
    match is_a_module_by_its_package(path) {
        Some(false) if !has_module_syntax && !is_typescript => ModuleKind::CommonJs,
        Some(false) => ModuleKind::Unknown,
        Some(true) | None => ModuleKind::EsModule,
    }
}

pub(crate) fn takes_a_default_import(root: &AnyJsRoot, path: &Utf8Path) -> bool {
    match path.extension() {
        Some("cjs" | "cts") => false,
        Some("ts" | "tsx" | "mts") => has_a_default_import_of_node(root),
        _ => has_module_syntax(root) || module_kind(root, path) == ModuleKind::EsModule,
    }
}

fn has_a_default_import_of_node(root: &AnyJsRoot) -> bool {
    root.syntax()
        .descendants()
        .filter_map(JsImportDefaultClause::cast)
        .filter_map(|clause| clause.source().ok())
        .any(|source| {
            source
                .syntax()
                .text_trimmed()
                .to_string()
                .trim_start_matches(['"', '\''])
                .starts_with("node:")
        })
}

fn has_module_syntax(root: &AnyJsRoot) -> bool {
    let AnyJsRoot::JsModule(module) = root else {
        return false;
    };
    module.items().syntax().children().any(|item| {
        let is_commonjs = || {
            item.children().any(|clause| {
                matches!(
                    clause.kind(),
                    JsSyntaxKind::TS_IMPORT_EQUALS_DECLARATION
                        | JsSyntaxKind::TS_EXPORT_ASSIGNMENT_CLAUSE
                )
            })
        };
        matches!(
            item.kind(),
            JsSyntaxKind::JS_IMPORT | JsSyntaxKind::JS_EXPORT
        ) && !is_commonjs()
            && !is_only_about_types(&item)
    }) || root
        .syntax()
        .descendants()
        .any(|node| node.kind() == JsSyntaxKind::JS_IMPORT_META_EXPRESSION)
}

fn is_only_about_types(item: &JsSyntaxNode) -> bool {
    let words: Vec<_> = item
        .descendants_tokens(Direction::Next)
        .take(3)
        .map(|token| token.token_text_trimmed())
        .collect();
    match words.iter().map(|word| word.text()).collect::<Vec<_>>()[..] {
        ["import", "type", next] => !matches!(next, "from" | ","),
        ["export", "type" | "interface" | "declare", ..] => true,
        _ => false,
    }
}

fn uses_commonjs(root: &AnyJsRoot) -> bool {
    root.syntax()
        .descendants()
        .filter_map(JsReferenceIdentifier::cast)
        .any(|reference| {
            let Ok(name) = reference.value_token() else {
                return false;
            };
            let parent = || {
                reference
                    .syntax()
                    .grand_parent()
                    .filter(|node| node.first_token().is_some_and(|first| first == name))
            };
            match name.text_trimmed() {
                "require" => parent().is_some_and(|node| JsCallExpression::can_cast(node.kind())),
                "exports" => parent().is_some_and(|node| {
                    matches!(
                        node.kind(),
                        JsSyntaxKind::JS_STATIC_MEMBER_EXPRESSION
                            | JsSyntaxKind::JS_COMPUTED_MEMBER_EXPRESSION
                            | JsSyntaxKind::JS_STATIC_MEMBER_ASSIGNMENT
                            | JsSyntaxKind::JS_COMPUTED_MEMBER_ASSIGNMENT
                    )
                }),
                "module" => parent().is_some_and(|node| {
                    let member = JsStaticMemberExpression::cast_ref(&node)
                        .and_then(|member| member.member().ok())
                        .or_else(|| {
                            biome_js_syntax::JsStaticMemberAssignment::cast(node)
                                .and_then(|member| member.member().ok())
                        });
                    member
                        .and_then(|member| member.value_token().ok())
                        .is_some_and(|member| member.text_trimmed() == "exports")
                }),
                _ => false,
            }
        })
}

pub(crate) fn is_a_script_by_its_package(path: &Utf8Path) -> bool {
    path.extension() == Some("js")
        && manifest_of(path).is_some_and(|manifest| type_of(&manifest) == Some("commonjs"))
}

fn is_a_module_by_its_package(path: &Utf8Path) -> Option<bool> {
    Some(type_of(&manifest_of(path)?) == Some("module"))
}

fn type_of(manifest: &Value) -> Option<&str> {
    manifest.get("type").and_then(Value::as_str)
}

fn manifest_of(path: &Utf8Path) -> Option<Value> {
    let path = camino::absolute_utf8(path).ok()?;
    let text = path
        .ancestors()
        .skip(1)
        .find_map(|folder| std::fs::read_to_string(folder.join("package.json")).ok())?;
    serde_json::from_str(&text).ok()
}
