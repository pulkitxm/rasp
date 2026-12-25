use super::Linter;
use super::inheritance::{Kind, Returned};
use crate::Result;
use crate::ast::{NamedType, Node, NodeId};
use crate::token::TokenId;

pub(super) const RULE: &str = "prefer_void_to_null";

impl Linter<'_> {
    pub(super) fn is_null_type(&self, node: NodeId, named: &NamedType) -> bool {
        let ast = self.ast;
        let is_alias = named.import_prefix.is_none()
            && self
                .top_level(ast.lexeme(named.name))
                .is_some_and(|found| matches!(ast.node(found), Node::GenericTypeAlias(_)));
        let (ty, is_nullable) = if is_alias {
            self.expanded(node)
        } else {
            (node, named.question.is_some())
        };
        let Node::NamedType(named) = ast.node(ty) else {
            return false;
        };
        let name = ast.lexeme(named.name);
        (name == "Null" || name == "Never" && is_nullable)
            && if named.import_prefix.is_some() {
                self.is_of_prefixed_core(named)
            } else {
                self.resolve(ty, name).is_none()
            }
    }

    fn has_plain_name(&self, ty: NodeId) -> bool {
        matches!(self.ast.node(self.expanded(ty).0), Node::NamedType(named)
            if named.import_prefix.is_none() && self.ast.lexeme(named.name) == "Null")
    }

    pub(super) fn null_type(&mut self, node: NodeId, name: TokenId) -> Result<()> {
        let ast = self.ast;
        let Some(parent) = ast.parent(node) else {
            return Ok(());
        };
        if self.is_replaced("Null") && self.has_plain_name(node) {
            return Ok(());
        }
        let outer = ast.parent(parent);
        let outer_node = outer.map(|outer| ast.node(outer));
        let mut is_known = true;
        match ast.node(parent) {
            Node::TypeLiteral(_)
            | Node::GenericFunctionType(_)
            | Node::CastPattern(_)
            | Node::AsExpression(_)
            | Node::ExtensionOnClause(_) => return Ok(()),
            Node::RegularFormalParameter(_) => {
                let owner = outer.and_then(|list| ast.parent(list));
                match owner.map(|owner| (ast.node(owner), ast.parent(owner))) {
                    Some((Node::GenericFunctionType(_), _)) => return Ok(()),
                    Some((Node::PrimaryConstructorDeclaration(_), Some(owner)))
                        if matches!(ast.node(owner), Node::ExtensionTypeDeclaration(_)) =>
                    {
                        return Ok(());
                    }
                    _ => {}
                }
            }
            Node::VariableDeclarationList(_)
                if !matches!(outer_node, Some(Node::FieldDeclaration(_))) =>
            {
                return Ok(());
            }
            Node::TypeArgumentList(_) => match outer_node {
                Some(Node::ListLiteral(literal)) if literal.elements.is_empty() => return Ok(()),
                Some(Node::SetOrMapLiteral(literal)) if literal.elements.is_empty() => {
                    return Ok(());
                }
                _ => {}
            },
            Node::MethodDeclaration(method) => {
                let owner = self.owner(parent);
                if let Some(owner) = owner.filter(|_| method.modifier_keyword.is_none()) {
                    let name = self.key_of(method);
                    match self.overridden(owner, name, Kind::Read)?.returned {
                        None | Some(Returned::Void | Returned::FutureOrVoid) => {}
                        Some(Returned::Unknown) => is_known = false,
                        Some(_) => return Ok(()),
                    }
                }
            }
            _ => {}
        }
        if is_known {
            self.report_token(RULE, name, "Unnecessary use of the type 'Null'.");
        } else {
            self.mark_uncertain_token(RULE, name);
        }
        Ok(())
    }
}
