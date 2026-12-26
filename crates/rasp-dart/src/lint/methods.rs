use super::annotated_types::RETURN_TYPES;
use super::creations::{Creation, STATIC_CONSTRUCTORS, is_type_like};
use super::declarations::Only;
use super::inheritance::{Kind, Returned};
use super::libraries::CORE_TYPES;
use super::references::is_private;
use super::scope::Declaration;
use super::{Linter, bool_parameters};
use crate::Result;
use crate::ast::{MethodDeclaration, Node, NodeId};
use crate::token::{TokenId, TokenKind};

const RETURN_THIS: &str = "avoid_returning_this";
const SETTER_METHODS: &str = "use_setters_to_change_properties";
const TO_AND_AS: &str = "use_to_and_as_if_applicable";
const VOID_ASYNC: &str = "avoid_void_async";

fn starts_with_to_or_as(name: &str) -> bool {
    let name = name.strip_prefix('_').unwrap_or(name);
    ["to", "as"].iter().any(|start| {
        name.strip_prefix(start)
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))
    })
}

impl Linter<'_> {
    pub(super) fn function(&mut self, node: NodeId) -> Result<()> {
        let ast = self.ast;
        let Node::FunctionDeclaration(function) = ast.node(node) else {
            return Ok(());
        };
        let Node::FunctionExpression(expression) = ast.node(function.function_expression) else {
            return Ok(());
        };
        let name = ast.lexeme(function.name);
        let is_top_level = ast
            .parent(node)
            .is_some_and(|parent| matches!(ast.node(parent), Node::CompilationUnit(_)));
        if !(name == "main" && is_top_level) {
            self.void_async(node, function.name, function.return_type, expression.body)?;
        }
        if function.augment_keyword.is_some() {
            return Ok(());
        }
        let is_untyped =
            function.return_type.is_none() && !self.is_setter(function.property_keyword);
        if is_untyped {
            self.return_type("function", function.name);
        }
        if is_private(name) {
            return Ok(());
        }
        if is_top_level && is_untyped {
            self.unannotated(function.name);
        } else if is_top_level && let Some(list) = expression.parameters {
            self.untyped_parameters(list);
        }
        if let Some(list) = expression.parameters
            && self.is_enabled(bool_parameters::RULE)
            && let Some(found) = self.second_bool(list)
        {
            self.bool_parameter(&found);
        }
        Ok(())
    }

    pub(super) fn method(&mut self, node: NodeId, method: &MethodDeclaration) -> Result<()> {
        let ast = self.ast;
        let name = ast.lexeme(method.name);
        self.void_async(node, method.name, method.return_type, method.body)?;
        if self.is_enabled(RETURN_THIS) && method.operator_keyword.is_none() {
            self.returned_this(node, method)?;
        }
        if self.is_enabled(SETTER_METHODS) {
            self.setter_method(node, method)?;
        }
        if self.is_enabled(TO_AND_AS) {
            self.conversion(node, method)?;
        }
        if self.is_enabled(STATIC_CONSTRUCTORS) && method.modifier_keyword.is_some() {
            self.static_constructor(node, method)?;
        }
        if method.augment_keyword.is_some() {
            return Ok(());
        }
        let is_setter = self.is_setter(method.property_keyword);
        if method.return_type.is_none() && !is_setter && name != "[]=" {
            let is_test = (name.starts_with("test_") || name.starts_with("solo_test_"))
                && self.is_enabled(RETURN_TYPES)
                && self.is_in_test_directory();
            if !is_test {
                self.return_type("method", method.name);
            }
            if !is_private(name) {
                self.unannotated(method.name);
            }
        }
        if is_private(name) {
            return Ok(());
        }
        let Some(list) = method.parameters else {
            return Ok(());
        };
        self.untyped_parameters(list);
        if self.is_enabled(bool_parameters::RULE)
            && method.property_keyword.is_none()
            && method.operator_keyword.is_none()
            && let Some(found) = self.second_bool(list)
        {
            match self.overrides(node, name)? {
                Some(true) => {}
                Some(false) => self.bool_parameter(&found),
                None => self.uncertain_bools(&found),
            }
        }
        Ok(())
    }

    fn is_async(&self, body: NodeId) -> bool {
        let (keyword, star) = match self.ast.node(body) {
            Node::BlockFunctionBody(body) => (body.keyword, body.star),
            Node::ExpressionFunctionBody(body) => (body.keyword, body.star),
            _ => return false,
        };
        star.is_none()
            && keyword.is_some_and(|keyword| self.ast.kind(keyword) == TokenKind::KwAsync)
    }

    fn void_async(
        &mut self,
        node: NodeId,
        name: TokenId,
        ty: Option<NodeId>,
        body: NodeId,
    ) -> Result<()> {
        if !self.is_enabled(VOID_ASYNC) || !self.is_async(body) {
            return Ok(());
        }
        let ast = self.ast;
        let answer = match ty {
            Some(ty) => self.is_void(ty).filter(|_| !self.may_be_alias(ty)),
            None => match ast.node(node) {
                Node::MethodDeclaration(method) => self.returns_void(node, method)?,
                _ => Some(false),
            },
        };
        match answer {
            Some(true) => self.report_token(
                VOID_ASYNC,
                name,
                "An 'async' function should have a 'Future' return type when it doesn't return a value.",
            ),
            Some(false) => {}
            None => self.mark_uncertain_token(VOID_ASYNC, name),
        }
        Ok(())
    }

    fn returns_void(&mut self, node: NodeId, method: &MethodDeclaration) -> Result<Option<bool>> {
        let name = self.key_of(method);
        if name == "[]=" {
            return Ok(Some(true));
        }
        let Some(owner) = self
            .owner(node)
            .filter(|_| method.modifier_keyword.is_none())
            .filter(|&owner| !matches!(self.ast.node(owner), Node::ExtensionTypeDeclaration(_)))
        else {
            return Ok(Some(false));
        };
        Ok(match self.overridden(owner, name, Kind::Read)?.returned {
            Some(Returned::Unknown) => None,
            returned => Some(returned == Some(Returned::Void)),
        })
    }

    pub(super) fn is_void(&self, ty: NodeId) -> Option<bool> {
        let (ty, _) = self.expanded(ty);
        let is_void = self.is_plain(ty, "void");
        (is_void || !self.is_alias(ty)).then_some(is_void)
    }

    fn may_be_alias(&self, ty: NodeId) -> bool {
        let (ty, _) = self.expanded(ty);
        matches!(self.ast.node(ty), Node::NamedType(named)
            if !self.is_of_prefixed_core(named)
                && !CORE_TYPES.contains_key(self.ast.lexeme(named.name))
                && is_type_like(self.ast.lexeme(named.name))
                && (named.import_prefix.is_some()
                    || self.resolve(ty, self.ast.lexeme(named.name)).is_none()))
    }

    fn returned_this(&mut self, node: NodeId, method: &MethodDeclaration) -> Result<()> {
        let ast = self.ast;
        let Some(owner) = self.owner(node) else {
            return Ok(());
        };
        let is_type = matches!(
            ast.node(owner),
            Node::ClassDeclaration(_) | Node::EnumDeclaration(_) | Node::MixinDeclaration(_)
        );
        let Some(returned) = method.return_type.map(|ty| self.expanded(ty).0) else {
            return Ok(());
        };
        let Node::NamedType(ty) = ast.node(returned) else {
            return Ok(());
        };
        if !is_type {
            return Ok(());
        }
        let is_this = |node: NodeId| matches!(ast.node(node), Node::ThisExpression(_));
        let found = match ast.node(method.body) {
            Node::ExpressionFunctionBody(body) if is_this(body.expression) => method.name,
            Node::BlockFunctionBody(body) => {
                let mut open = vec![body.block];
                let mut first = None;
                while let Some(node) = open.pop() {
                    match ast.node(node) {
                        Node::FunctionExpression(_) => continue,
                        Node::ReturnStatement(statement) => {
                            let Some(value) = statement.expression.filter(|&value| is_this(value))
                            else {
                                return Ok(());
                            };
                            let token = ast.begin(value);
                            let is_earlier =
                                |known: TokenId| ast.token(known).offset < ast.token(token).offset;
                            first = first.filter(|&known| is_earlier(known)).or(Some(token));
                        }
                        _ => {}
                    }
                    ast.for_each_child(node, &mut |child| open.push(child));
                }
                match first {
                    Some(first) => first,
                    None => return Ok(()),
                }
            }
            _ => return Ok(()),
        };
        let name = ast.lexeme(ty.name);
        let is_own = match self.resolve(returned, name) {
            _ if ty.import_prefix.is_some() => !self.is_of_prefixed_core(ty) && is_type_like(name),
            Some(Declaration::TopLevel(declaration, _)) => {
                declaration == owner || matches!(ast.node(declaration), Node::GenericTypeAlias(_))
            }
            Some(_) => false,
            None => !CORE_TYPES.contains_key(name) && is_type_like(name),
        };
        if !is_own {
            return Ok(());
        }
        let is_known = self.is_own_type(returned, owner);
        match self.overrides(node, ast.lexeme(method.name))? {
            Some(true) => {}
            Some(false) if is_known => {
                self.report_token(RETURN_THIS, found, "Don't return 'this' from a method.");
            }
            _ => self.mark_uncertain_token(RETURN_THIS, found),
        }
        Ok(())
    }

    fn is_own_type(&self, ty: NodeId, owner: NodeId) -> bool {
        matches!(self.ast.node(ty), Node::NamedType(named)
            if named.import_prefix.is_none()
                && self.top_level(self.ast.lexeme(named.name)) == Some(owner))
    }

    fn setter_method(&mut self, node: NodeId, method: &MethodDeclaration) -> Result<()> {
        let ast = self.ast;
        let Some(Node::FormalParameterList(list)) = method.parameters.map(|list| ast.node(list))
        else {
            return Ok(());
        };
        let &[parameter] = ast.list(list.parameters) else {
            return Ok(());
        };
        let Some(Only::Arrow(value) | Only::Run(value)) = self.only_expression(method.body) else {
            return Ok(());
        };
        let Node::AssignmentExpression(assignment) = ast.node(value) else {
            return Ok(());
        };
        let is_parameter = self.parameter_name(parameter).is_some_and(|name| {
            self.bindings()
                .target(self.unparenthesized(assignment.right_hand_side))
                == Some(name)
        });
        let is_plain = method.property_keyword.is_none()
            && ast.kind(assignment.operator) == TokenKind::Eq
            && is_parameter;
        let is_void = method.return_type.map(|ty| self.is_void(ty));
        if !is_plain || matches!(is_void, None | Some(Some(false))) {
            return Ok(());
        }
        let is_field = self.is_field(assignment.left_hand_side);
        if is_field == Some(false) {
            return Ok(());
        }
        match self.overrides(node, ast.lexeme(method.name))? {
            Some(true) => {}
            Some(false) if is_field.is_some() && is_void == Some(Some(true)) => self.report_token(
                SETTER_METHODS,
                method.name,
                "The method is used to change a property.",
            ),
            _ => self.mark_uncertain_token(SETTER_METHODS, method.name),
        }
        Ok(())
    }

    fn is_field(&self, target: NodeId) -> Option<bool> {
        let ast = self.ast;
        match ast.node(target) {
            Node::SimpleIdentifier(_) => {
                if self.bindings().target(target).is_some() {
                    return Some(false);
                }
                match self.resolve(target, ast.text(target)) {
                    Some(Declaration::Member(..)) => Some(true),
                    Some(_) => Some(false),
                    None => None,
                }
            }
            Node::PropertyAccess(access)
                if access
                    .target
                    .is_some_and(|target| matches!(ast.node(target), Node::ThisExpression(_))) =>
            {
                let name = ast.text(access.property_name);
                match self.resolve(target, name) {
                    Some(Declaration::Member(..)) => Some(true),
                    _ => None,
                }
            }
            Node::PropertyAccess(_) | Node::PrefixedIdentifier(_) => None,
            _ => Some(false),
        }
    }

    fn conversion(&mut self, node: NodeId, method: &MethodDeclaration) -> Result<()> {
        let ast = self.ast;
        let Some(Node::FormalParameterList(list)) = method.parameters.map(|list| ast.node(list))
        else {
            return Ok(());
        };
        let name = ast.lexeme(method.name);
        if !list.parameters.is_empty() || starts_with_to_or_as(name) {
            return Ok(());
        }
        let Some(Only::Arrow(value) | Only::Returned(value, _)) = self.only_expression(method.body)
        else {
            return Ok(());
        };
        let value = self.unparenthesized(value);
        let arguments = match ast.node(value) {
            Node::InstanceCreationExpression(creation) => creation.argument_list,
            Node::MethodInvocation(call) => call.argument_list,
            _ => return Ok(()),
        };
        let Node::ArgumentList(arguments) = ast.node(arguments) else {
            return Ok(());
        };
        let is_this = matches!(ast.list(arguments.arguments), &[only]
            if matches!(ast.node(only), Node::ThisExpression(_)));
        let is_void = method.return_type.map(|ty| self.is_void(ty));
        let creation = self.creation(value);
        if !is_this || is_void == Some(Some(true)) || creation == Creation::No {
            return Ok(());
        }
        match self.overrides(node, name)? {
            Some(true) => {}
            Some(false) if creation != Creation::Unknown && is_void != Some(None) => self
                .report_token(
                    TO_AND_AS,
                    method.name,
                    "Start the name of the method with 'to' or 'as'.",
                ),
            _ => self.mark_uncertain_token(TO_AND_AS, method.name),
        }
        Ok(())
    }

    pub(super) fn cast_in_equals(&mut self, node: NodeId, value: NodeId) {
        const RULE: &str = "test_types_in_equals";
        let ast = self.ast;
        if !self.is_enabled(RULE) || !matches!(ast.node(value), Node::SimpleIdentifier(_)) {
            return;
        }
        let method = self
            .ancestors(node)
            .find(|&ancestor| matches!(ast.node(ancestor), Node::MethodDeclaration(_)));
        let Some(method) = method else {
            return;
        };
        let Node::MethodDeclaration(equals) = ast.node(method) else {
            return;
        };
        let Some(Node::FormalParameterList(list)) = equals.parameters.map(|list| ast.node(list))
        else {
            return;
        };
        let is_parameter = matches!(ast.list(list.parameters), &[only]
            if self.parameter_name(only)
                .is_some_and(|name| ast.lexeme(name) == ast.text(value)));
        if equals.operator_keyword.is_none() || ast.lexeme(equals.name) != "==" || !is_parameter {
            return;
        }
        let name = self
            .owner(method)
            .and_then(|owner| self.type_name_of(owner))
            .map_or("unknown", |name| ast.lexeme(name));
        self.report_node(
            RULE,
            node,
            format!("Missing type test for '{name}' in '=='."),
        );
    }
}
