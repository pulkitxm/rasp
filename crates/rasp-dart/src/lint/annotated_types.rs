use super::Linter;
use super::creations::Creation;
use super::names::is_just_underscores;
use super::references::is_private;
use crate::ast::{Node, NodeId};
use crate::token::{TokenId, TokenKind};

const TEST_FOLDERS: [&str; 4] = ["integration_test", "test", "test_driver", "testing"];
const PUBLIC_APIS: &str = "type_annotate_public_apis";
pub(super) const RETURN_TYPES: &str = "always_declare_return_types";

impl Linter<'_> {
    pub(super) fn unannotated(&mut self, name: TokenId) {
        self.report_token(
            PUBLIC_APIS,
            name,
            "Missing type annotation on a public API.",
        );
    }

    pub(super) fn return_type(&mut self, kind: &str, name: TokenId) {
        self.report_token(
            RETURN_TYPES,
            name,
            format!(
                "The {kind} '{}' should have a return type but doesn't.",
                self.ast.lexeme(name)
            ),
        );
    }

    pub(super) fn untyped_parameters(&mut self, list: NodeId) {
        if !self.is_enabled(PUBLIC_APIS) {
            return;
        }
        let ast = self.ast;
        let mut open = vec![list];
        while let Some(list) = open.pop() {
            let Node::FormalParameterList(list) = ast.node(list) else {
                continue;
            };
            for &parameter in ast.list(list.parameters) {
                let suffix = match ast.node(parameter) {
                    Node::RegularFormalParameter(formal) => {
                        let has_name = formal
                            .name
                            .is_some_and(|name| !is_just_underscores(ast.lexeme(name)));
                        if has_name && formal.ty.is_none() {
                            self.report_node(
                                PUBLIC_APIS,
                                parameter,
                                "Missing type annotation on a public API.",
                            );
                        }
                        None
                    }
                    Node::FieldFormalParameter(formal) => formal.function_typed_suffix,
                    Node::SuperFormalParameter(formal) => formal.function_typed_suffix,
                    _ => None,
                };
                if let Some(Node::FunctionTypedFormalParameterSuffix(suffix)) =
                    suffix.map(|suffix| ast.node(suffix))
                {
                    open.push(suffix.formal_parameters);
                }
            }
        }
    }

    pub(super) fn untyped_variables(&mut self, list: NodeId) {
        if !self.is_enabled(PUBLIC_APIS) {
            return;
        }
        let ast = self.ast;
        let Node::VariableDeclarationList(list) = ast.node(list) else {
            return;
        };
        let is_const = list
            .keyword
            .is_some_and(|keyword| ast.kind(keyword) == TokenKind::KwConst);
        if is_const || list.ty.is_some() {
            return;
        }
        for &variable in ast.list(list.variables) {
            let Node::VariableDeclaration(declaration) = ast.node(variable) else {
                continue;
            };
            if is_private(ast.lexeme(declaration.name)) {
                continue;
            }
            let has_type = match declaration.initializer {
                Some(value) if self.is_final(list.keyword) => self.has_inferred_type(value),
                _ => Some(false),
            };
            match has_type {
                Some(true) => {}
                Some(false) => self.unannotated(declaration.name),
                None => self.mark_uncertain(PUBLIC_APIS, variable),
            }
        }
    }

    fn has_inferred_type(&self, value: NodeId) -> Option<bool> {
        let ast = self.ast;
        if let Some(value) = self.value(value) {
            return (!value.name.is_empty()).then_some(!matches!(value.name, "dynamic" | "Null"));
        }
        let is_created = match ast.node(value) {
            Node::InstanceCreationExpression(_)
            | Node::SetOrMapLiteral(_)
            | Node::DotShorthandConstructorInvocation(_)
            | Node::TypeLiteral(_)
            | Node::ConstructorReference(_)
            | Node::ThisExpression(_) => true,
            Node::MethodInvocation(_) => {
                matches!(self.creation(value), Creation::Of(_) | Creation::Elsewhere)
            }
            Node::CascadeExpression(cascade) => return self.has_inferred_type(cascade.target),
            Node::ParenthesizedExpression(inner) => {
                return self.has_inferred_type(inner.expression);
            }
            _ => false,
        };
        is_created.then_some(true)
    }

    pub(super) fn is_in_test_directory(&self) -> bool {
        let folders = self.path.ancestors().skip(1);
        let mut inner = None;
        for folder in folders {
            if folder.join("pubspec.yaml").is_file() {
                break;
            }
            inner = folder.file_name();
        }
        inner.is_some_and(|name| TEST_FOLDERS.iter().any(|folder| name == *folder))
    }
}
