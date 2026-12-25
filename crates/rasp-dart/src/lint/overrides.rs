use super::Linter;
use super::comments;
use super::declarations::Only;
use super::inheritance::{Declared, Inherited, Kind};
use super::libraries::Answer;
use super::types::Type;
use crate::Result;
use crate::ast::{MethodDeclaration, Node, NodeId, NodeList, ParameterKind};
use crate::token::{TokenId, TokenKind};

const RULE: &str = "unnecessary_overrides";

struct DeclaredParameter {
    kind: ParameterKind,
    is_covariant: bool,
    ty: Option<NodeId>,
    name: Option<TokenId>,
    value: Option<NodeId>,
}

impl Linter<'_> {
    pub(super) fn repeated_override(&mut self, node: NodeId) -> Result<()> {
        let ast = self.ast;
        if !self.is_enabled(RULE) {
            return Ok(());
        }
        let Node::MethodDeclaration(method) = ast.node(node) else {
            return Ok(());
        };
        let name = ast.lexeme(method.name);
        if method.modifier_keyword.is_some()
            || name == "noSuchMethod"
            || self.is_unary_minus(method)
            || !self.only_calls_super(method)
            || comments::of(ast, node).is_some()
        {
            return Ok(());
        }
        let mut is_protected = false;
        for mark in self.marks(node) {
            match mark.name {
                "override" if self.is_of_core(&mark) => {}
                "protected" => is_protected = true,
                _ => return Ok(()),
            }
        }
        let kind = if self.is_setter(method.property_keyword) {
            Kind::Write
        } else {
            Kind::Read
        };
        let Some(owner) = self.owner(node) else {
            return Ok(());
        };
        let overridden = self.overridden(owner, name, kind)?;
        let is_repeated = match overridden.of_super {
            Inherited::No => return Ok(()),
            Inherited::Unknown => None,
            Inherited::FromCore => self.repeats_object(method, name, overridden.declared),
            Inherited::From(found) => {
                let was_protected = self.has_annotation(found, "protected");
                if is_protected != was_protected {
                    return Ok(());
                }
                let has_further = match self.owner(found) {
                    Some(owner) => self.overridden(owner, name, kind)?.is_there != Answer::No,
                    None => false,
                };
                let has_all_types = overridden.declared == Declared::Once(found)
                    || self.has_all_types(method, kind);
                let is_same = self.has_same_signature(method, found, kind, has_further);
                is_same.filter(|is_same| !is_same || has_all_types)
            }
        };
        match is_repeated {
            Some(true) => self.report_token(RULE, method.name, "Unnecessary override."),
            Some(false) => {}
            None => self.mark_uncertain_token(RULE, method.name),
        }
        Ok(())
    }

    fn has_all_types(&self, method: &MethodDeclaration, kind: Kind) -> bool {
        let formals = self.formals(method.parameters);
        (kind == Kind::Write || method.return_type.is_some())
            && formals.iter().all(|formal| formal.ty.is_some())
    }

    pub(super) fn have_same_types(&self, one: NodeId, other: NodeId) -> bool {
        let (Node::MethodDeclaration(one), Node::MethodDeclaration(other)) =
            (self.ast.node(one), self.ast.node(other))
        else {
            return false;
        };
        let is_setter = self.is_setter(one.property_keyword);
        let kind = if is_setter { Kind::Write } else { Kind::Read };
        let is_typed = |method: &MethodDeclaration| self.has_all_types(method, kind);
        let has_same_parameters = match (one.parameters, other.parameters) {
            (None, None) => true,
            (Some(one), Some(other)) => self.same_parameter_lists(one, other) == Some(true),
            _ => false,
        };
        is_typed(one)
            && is_typed(other)
            && has_same_parameters
            && (is_setter || self.has_same_type(one.return_type, other.return_type) == Some(true))
    }

    fn repeats_object(
        &self,
        method: &MethodDeclaration,
        name: &str,
        declared: Declared,
    ) -> Option<bool> {
        let ast = self.ast;
        let returned = match name {
            "toString" => "String",
            "hashCode" => "int",
            "runtimeType" => "Type",
            "==" => "bool",
            _ => return None,
        };
        let has_type = match method.return_type {
            Some(ty) => self.same_type(Type::Core(returned), Type::Written(ty))?,
            None => true,
        };
        let parameters = self.formals(method.parameters);
        let has_parameters = match &parameters[..] {
            [] => name != "==",
            [only] => {
                name == "=="
                    && !only.is_covariant
                    && only.name.is_some_and(|name| ast.lexeme(name) == "other")
                    && match only.ty {
                        Some(ty) => self.same_type(Type::Core("Object"), Type::Written(ty))?,
                        None if declared == Declared::Nowhere => true,
                        None => return None,
                    }
            }
            _ => false,
        };
        Some(has_type && has_parameters)
    }

    fn formals(&self, list: Option<NodeId>) -> Vec<DeclaredParameter> {
        let ast = self.ast;
        let Some(Node::FormalParameterList(list)) = list.map(|list| ast.node(list)) else {
            return Vec::new();
        };
        let formals = ast.list(list.parameters).iter();
        formals
            .filter_map(|&parameter| match ast.node(parameter) {
                Node::RegularFormalParameter(formal) => Some(DeclaredParameter {
                    kind: formal.kind,
                    is_covariant: formal.covariant_keyword.is_some(),
                    ty: formal.ty.or(formal.function_typed_suffix),
                    name: formal.name,
                    value: match formal.default_clause.map(|clause| ast.node(clause)) {
                        Some(Node::FormalParameterDefaultClause(clause)) => Some(clause.value),
                        _ => None,
                    },
                }),
                _ => None,
            })
            .collect()
    }

    fn has_same_type(&self, own: Option<NodeId>, inherited: Option<NodeId>) -> Option<bool> {
        let Some(own) = own else {
            return Some(true);
        };
        let inherited = inherited?;
        if self.has_type_parameter(own) || self.has_type_parameter(inherited) {
            return None;
        }
        self.same_type(Type::Written(own), Type::Written(inherited))
    }

    fn has_same_signature(
        &self,
        method: &MethodDeclaration,
        found: NodeId,
        kind: Kind,
        has_further: bool,
    ) -> Option<bool> {
        let ast = self.ast;
        let found = match ast.node(found) {
            Node::MethodDeclaration(found) => found,
            Node::FieldDeclaration(field) => {
                let Node::VariableDeclarationList(list) = ast.node(field.fields) else {
                    return None;
                };
                if kind == Kind::Read {
                    return self.has_same_type(method.return_type, list.ty);
                }
                return match &self.formals(method.parameters)[..] {
                    [only]
                        if !only.is_covariant
                            && only.name.is_some_and(|name| ast.lexeme(name) == "value") =>
                    {
                        self.has_same_type(only.ty, list.ty)
                    }
                    _ => Some(false),
                };
            }
            _ => return None,
        };
        let (own, inherited) = (
            self.formals(method.parameters),
            self.formals(found.parameters),
        );
        if own.len() != inherited.len() {
            return Some(false);
        }
        let mut answer = if kind == Kind::Write {
            Some(true)
        } else {
            self.has_same_type(method.return_type, found.return_type)
        };
        for (own, inherited) in own.iter().zip(&inherited) {
            let text = |name: Option<TokenId>| name.map(|name| ast.lexeme(name));
            let adds_covariant = own.is_covariant && !inherited.is_covariant;
            let is_same_value = match (own.value, inherited.value) {
                (None, None) => true,
                (Some(own), Some(inherited)) => self.same_code(own, inherited),
                _ => false,
            };
            if own.kind != inherited.kind
                || adds_covariant && !has_further
                || text(own.name) != text(inherited.name)
                || !is_same_value
            {
                return Some(false);
            }
            match self
                .has_same_type(own.ty, inherited.ty)
                .filter(|is_same| !is_same || !adds_covariant)
            {
                Some(true) => {}
                Some(false) => return Some(false),
                None => answer = answer.filter(|is_same| !is_same),
            }
        }
        answer
    }

    fn only_calls_super(&self, method: &MethodDeclaration) -> bool {
        let ast = self.ast;
        let value = match self.only_expression(method.body) {
            Some(Only::Arrow(value) | Only::Run(value)) => value,
            Some(Only::Returned(value, keyword)) if !ast.has_comments_before(keyword) => value,
            _ => return false,
        };
        let names: Vec<Option<TokenId>> = self
            .formals(method.parameters)
            .iter()
            .map(|formal| formal.name)
            .collect();
        let name = ast.lexeme(method.name);
        let is_parameter = |node: NodeId, name: Option<TokenId>| {
            let node = self.unparenthesized(node);
            matches!(ast.node(node), Node::SimpleIdentifier(_))
                && name.is_some_and(|name| ast.text(node) == ast.lexeme(name))
        };
        let target = match ast.node(self.unparenthesized(value)) {
            Node::PropertyAccess(access) if ast.text(access.property_name) == name => access.target,
            Node::MethodInvocation(call) if ast.text(call.method_name) == name => {
                let Node::ArgumentList(list) = ast.node(call.argument_list) else {
                    return false;
                };
                if !self.passes_on(list.arguments, method.parameters) {
                    return false;
                }
                call.target
            }
            Node::BinaryExpression(binary) => {
                let is_same = ast.lexeme(binary.operator) == name
                    && matches!(names[..], [only] if is_parameter(binary.right_operand, only));
                is_same.then_some(binary.left_operand)
            }
            Node::PrefixExpression(prefix) => {
                let is_same = ast.lexeme(prefix.operator) == name && names.is_empty();
                is_same.then_some(prefix.operand)
            }
            Node::AssignmentExpression(assignment) => {
                match ast.node(self.unparenthesized(assignment.left_hand_side)) {
                    Node::PropertyAccess(access)
                        if ast.text(access.property_name) == name
                            && ast.kind(assignment.operator) == TokenKind::Eq
                            && matches!(names[..], [only]
                                if is_parameter(assignment.right_hand_side, only)) =>
                    {
                        access.target
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        target.is_some_and(|target| {
            matches!(ast.node(self.unparenthesized(target)), Node::SuperExpression(node)
                if !ast.has_comments_before(node.super_keyword))
        })
    }

    fn passes_on(&self, arguments: NodeList, parameters: Option<NodeId>) -> bool {
        let ast = self.ast;
        let formals = self.formals(parameters);
        let arguments = ast.list(arguments);
        if formals.len() != arguments.len() {
            return false;
        }
        let mut positional = formals.iter().filter(|formal| !formal.kind.is_named());
        arguments.iter().all(|&argument| {
            let (value, formal) = match ast.node(argument) {
                Node::NamedArgument(named) => (
                    named.argument_expression,
                    formals.iter().find(|formal| {
                        formal.kind.is_named()
                            && formal
                                .name
                                .is_some_and(|name| ast.lexeme(name) == ast.lexeme(named.name))
                    }),
                ),
                _ => (argument, positional.next()),
            };
            let name = formal.and_then(|formal| formal.name);
            let value = self.unparenthesized(value);
            matches!(ast.node(value), Node::SimpleIdentifier(_))
                && name.is_some_and(|name| ast.lexeme(name) == ast.text(value))
        })
    }
}
