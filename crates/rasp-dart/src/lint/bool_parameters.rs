use super::Linter;
use super::scope::Declaration;
use super::types::{Formal, Type};
use crate::Result;
use crate::ast::{Node, NodeId};

pub(super) const RULE: &str = "avoid_positional_boolean_parameters";

#[derive(Debug)]
pub(super) struct Bools {
    places: Vec<NodeId>,
    is_known: bool,
}

impl Linter<'_> {
    fn is_bool(&self, parameter: NodeId) -> Option<bool> {
        let ast = self.ast;
        let is_bool = |ty: NodeId| {
            if let Some(value) = self.written(ty) {
                return Some(value.is_core("bool"));
            }
            let Node::NamedType(named) = ast.node(ty) else {
                return Some(false);
            };
            let name = ast.lexeme(named.name);
            let is_alias = name.to_ascii_lowercase().contains("bool")
                && !matches!(self.resolve(ty, name), Some(Declaration::TypeParameter(_)));
            (!is_alias).then_some(false)
        };
        let (ty, suffix) = match ast.node(parameter) {
            Node::RegularFormalParameter(formal) => (formal.ty, formal.function_typed_suffix),
            Node::FieldFormalParameter(formal) => (formal.ty, formal.function_typed_suffix),
            Node::SuperFormalParameter(formal) => (formal.ty, formal.function_typed_suffix),
            _ => return Some(false),
        };
        if suffix.is_some() {
            return Some(false);
        }
        if let Some(ty) = ty {
            return is_bool(ty);
        }
        if matches!(ast.node(parameter), Node::RegularFormalParameter(_)) {
            return Some(false);
        }
        match self.formal(parameter) {
            Formal::Known(Type::Written(ty)) => is_bool(ty),
            Formal::Known(Type::Core(name)) => Some(name == "bool"),
            Formal::Public => Some(false),
            Formal::Elsewhere | Formal::Unknown => None,
        }
    }

    pub(super) fn second_bool(&self, list: NodeId) -> Option<Bools> {
        let ast = self.ast;
        let Node::FormalParameterList(list) = ast.node(list) else {
            return None;
        };
        let mut bools = Bools {
            places: Vec::new(),
            is_known: true,
        };
        let mut count = 0;
        for &parameter in ast.list(list.parameters) {
            if self.is_named_parameter(parameter) {
                continue;
            }
            let is_bool = self.is_bool(parameter);
            if is_bool == Some(false) {
                continue;
            }
            bools.is_known &= is_bool.is_some();
            count += 1;
            if count > 1 {
                bools.places.push(parameter);
            }
            if count > 1 && bools.is_known {
                break;
            }
        }
        (count > 1).then_some(bools)
    }

    pub(super) fn bool_parameter(&mut self, found: &Bools) {
        match found.places[..] {
            [parameter] if found.is_known => self.report_node(
                RULE,
                parameter,
                "'bool' parameters should be named parameters.",
            ),
            _ => self.uncertain_bools(found),
        }
    }

    pub(super) fn uncertain_bools(&mut self, found: &Bools) {
        for &parameter in &found.places {
            self.mark_uncertain(RULE, parameter);
        }
    }

    pub(super) fn function_type(&mut self, node: NodeId, list: NodeId) -> Result<()> {
        let ast = self.ast;
        let Some(found) = self.second_bool(list) else {
            return Ok(());
        };
        let mut method = None;
        for ancestor in self.ancestors(node) {
            match ast.node(ancestor) {
                Node::BlockFunctionBody(_) | Node::ExpressionFunctionBody(_) => break,
                Node::MethodDeclaration(declaration) => {
                    method = Some((ancestor, declaration));
                    break;
                }
                _ => {}
            }
        }
        let is_fixed = match method {
            Some((_, declaration)) if declaration.augment_keyword.is_some() => Some(true),
            Some((method, declaration)) => self.overrides(method, ast.lexeme(declaration.name))?,
            None => Some(false),
        };
        match is_fixed {
            Some(true) => {}
            Some(false) => self.bool_parameter(&found),
            None => self.uncertain_bools(&found),
        }
        Ok(())
    }
}
