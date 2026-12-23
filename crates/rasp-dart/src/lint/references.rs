use super::Linter;
use super::libraries::{Answer, CORE_TYPES, OBJECT_MEMBERS, PRINT, Source};
use super::names::is_just_underscores;
use super::rules::directives;
use super::scope::{self, Declaration};
use crate::Result;
use crate::ast::{Node, NodeId, NodeList, VariableDeclarationList};
use crate::options::Version;
use crate::token::{TokenId, TokenKind};

pub(super) const WILDCARDS: Version = Version::new(3, 7);
const NULL_AWARE_ELEMENTS: Version = Version::new(3, 8);
const PRIVATE_NAMED_PARAMETERS: Version = Version::new(3, 12);
const AVOID_PRINT: &str = "avoid_print";

pub(super) fn is_private(name: &str) -> bool {
    name.starts_with('_')
}

enum Membership {
    Known(bool),
    Unknown,
    OfCoreType(&'static str),
}

struct Field {
    name: TokenId,
    list: NodeId,
    initializer: Option<NodeId>,
    is_static: bool,
}

pub(super) struct Parameter {
    pub(super) name: TokenId,
    ty: Option<NodeId>,
    is_function: bool,
    is_named: bool,
}

impl Linter<'_> {
    pub(super) fn references(&mut self, node: NodeId) -> Result<()> {
        let ast = self.ast;
        match ast.node(node) {
            Node::SimpleIdentifier(_) => self.wildcard_use(node),
            Node::MethodInvocation(_) => {
                self.print_call(node)?;
                self.cascaded_add(node);
                self.map_from_iterable(node);
            }
            Node::InstanceCreationExpression(_) => self.map_from_iterable(node),
            Node::PropertyAccess(access) => {
                if let Some(target) = access.target
                    && ast.kind(access.operator) == TokenKind::Period
                {
                    self.this_qualifier(target, access.property_name)?;
                }
            }
            Node::ConstructorFieldInitializer(initializer) => {
                if let Some(this) = initializer.this_keyword {
                    self.unnecessary_this(this);
                }
            }
            Node::IfElement(_) => self.null_check_element(node),
            Node::VariableDeclarationList(list) => self.function_variables(node, list),
            Node::ClassDeclaration(class) => {
                if let Node::BlockClassBody(body) = ast.node(class.body) {
                    self.equality(body.members);
                    self.wrapped_fields(body.members);
                }
            }
            Node::ExtensionTypeDeclaration(declaration) => {
                if let Node::BlockClassBody(body) = ast.node(declaration.body) {
                    self.wrapped_fields(body.members);
                }
            }
            Node::ConstructorDeclaration(_) | Node::PrimaryConstructorBody(_) => {
                self.initializing_formals(node);
            }
            Node::MethodDeclaration(method) => {
                if self.is_getter(method.property_keyword) {
                    self.recursive_getter(node, method.name, method.body);
                }
            }
            Node::FunctionDeclaration(function) => {
                if self.is_getter(function.property_keyword) {
                    self.recursive_getter(node, function.name, function.function_expression);
                }
            }
            Node::FieldFormalParameter(_) | Node::SuperFormalParameter(_) => {
                self.typed_formal(node)
            }
            Node::FormalParameterList(list) => self.unused_parameters(node, list.parameters),
            _ => {}
        }
        if let Node::MethodInvocation(call) = ast.node(node)
            && let Some(target) = call.target
            && call
                .operator
                .is_some_and(|operator| ast.kind(operator) == TokenKind::Period)
        {
            self.this_qualifier(target, call.method_name)?;
        }
        Ok(())
    }

    pub(super) fn resolve(&self, node: NodeId, name: &str) -> Option<Declaration> {
        scope::resolve(self.ast, node, name, self.language_version >= WILDCARDS)
    }

    fn resolve_reference(&self, identifier: NodeId) -> Option<Declaration> {
        if !scope::is_reference(self.ast, identifier) {
            return None;
        }
        self.resolve(identifier, self.ast.text(identifier))
    }

    fn is_getter(&self, keyword: Option<TokenId>) -> bool {
        keyword.is_some_and(|keyword| self.ast.kind(keyword) == TokenKind::KwGet)
    }

    fn is_assigned(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let mut target = node;
        while let Some(parent) = ast.parent(target) {
            match ast.node(parent) {
                Node::ParenthesizedExpression(_) => target = parent,
                Node::AssignmentExpression(assignment) => {
                    return assignment.left_hand_side == target;
                }
                Node::PostfixExpression(expression) => {
                    return ast.kind(expression.operator) != TokenKind::Bang;
                }
                Node::PrefixExpression(expression) => {
                    return matches!(
                        ast.kind(expression.operator),
                        TokenKind::PlusPlus | TokenKind::MinusMinus
                    );
                }
                Node::ForEachPartsWithIdentifier(parts) => return parts.identifier == target,
                _ => return false,
            }
        }
        false
    }

    fn wildcard_use(&mut self, node: NodeId) {
        if self.language_version >= WILDCARDS || !is_just_underscores(self.ast.text(node)) {
            return;
        }
        if let Some(Declaration::Local(_) | Declaration::Parameter(_)) =
            self.resolve_reference(node)
        {
            self.report_node(
                "no_wildcard_variable_uses",
                node,
                "The referenced identifier is a wildcard.",
            );
        }
    }

    fn unused_parameters(&mut self, node: NodeId, parameters: NodeList) {
        const RULE: &str = "unnecessary_underscores";
        if self.language_version < WILDCARDS {
            return;
        }
        let ast = self.ast;
        let Some(owner) = ast.parent(node) else {
            return;
        };
        let is_primary = matches!(ast.node(owner), Node::PrimaryConstructorDeclaration(_));
        if is_primary
            && matches!(
                ast.parent(owner).map(|id| ast.node(id)),
                Some(Node::ExtensionTypeDeclaration(_))
            )
        {
            return;
        }
        let body = match ast.node(owner) {
            Node::PrimaryConstructorDeclaration(_) => {
                self.primary_body(owner)
                    .and_then(|body| match ast.node(body) {
                        Node::PrimaryConstructorBody(body) => Some(body.body),
                        _ => None,
                    })
            }
            Node::MethodDeclaration(method) => Some(method.body),
            Node::ConstructorDeclaration(constructor) => Some(constructor.body),
            Node::FunctionExpression(function)
                if ast.parent(owner).is_some_and(|parent| {
                    matches!(ast.node(parent), Node::FunctionDeclaration(_))
                }) =>
            {
                Some(function.body)
            }
            _ => None,
        };
        for &parameter in ast.list(parameters) {
            if is_primary && matches!(ast.node(parameter), Node::FieldFormalParameter(_)) {
                continue;
            }
            if let Some(name) = self.parameter_name(parameter)
                && self.is_long_underscore(name)
                && !body.is_some_and(|body| self.is_used(body, name))
            {
                self.report_token(RULE, name, "Unnecessary use of multiple underscores.");
            }
        }
    }

    fn primary_body(&self, primary: NodeId) -> Option<NodeId> {
        let ast = self.ast;
        let members = match ast.node(ast.parent(primary)?) {
            Node::ClassDeclaration(class) => match ast.node(class.body) {
                Node::BlockClassBody(body) => body.members,
                _ => return None,
            },
            Node::EnumDeclaration(declaration) => match ast.node(declaration.body) {
                Node::BlockEnumBody(body) => body.members,
                _ => return None,
            },
            _ => return None,
        };
        ast.list(members)
            .iter()
            .copied()
            .find(|&member| matches!(ast.node(member), Node::PrimaryConstructorBody(_)))
    }

    fn unused_variables(&mut self, node: NodeId, list: &VariableDeclarationList) {
        if self.language_version < WILDCARDS {
            return;
        }
        let ast = self.ast;
        let Some(scope) = ast.parent(node).and_then(|owner| match ast.node(owner) {
            Node::VariableDeclarationStatement(_) | Node::ForPartsWithDeclarations(_) => {
                ast.parent(owner)
            }
            _ => None,
        }) else {
            return;
        };
        for &variable in ast.list(list.variables) {
            if let Node::VariableDeclaration(variable) = ast.node(variable)
                && self.is_long_underscore(variable.name)
                && !self.is_used(scope, variable.name)
            {
                self.report_token(
                    "unnecessary_underscores",
                    variable.name,
                    "Unnecessary use of multiple underscores.",
                );
            }
        }
    }

    fn is_long_underscore(&self, name: TokenId) -> bool {
        let name = self.ast.lexeme(name);
        name.len() > 1 && is_just_underscores(name)
    }

    fn uses(&self, root: NodeId, name: TokenId) -> usize {
        let ast = self.ast;
        let text = ast.lexeme(name);
        let mut count = 0;
        scope::walk(ast, root, &mut |node| {
            if matches!(ast.node(node), Node::SimpleIdentifier(_))
                && ast.text(node) == text
                && self.resolve_reference(node).is_some_and(|found| {
                    matches!(found, Declaration::Local(token) | Declaration::Parameter(token)
                        if token == name)
                })
            {
                count += 1;
            }
        });
        count
    }

    fn is_used(&self, root: NodeId, name: TokenId) -> bool {
        self.uses(root, name) > 0
    }

    fn is_core_name(&self, node: NodeId, name: &str) -> bool {
        self.ast.text(node) == name && self.resolve_reference(node).is_none()
    }

    fn imports(&mut self, name: &'static str) -> Result<Answer> {
        if let Some(&known) = self.imported.get(name) {
            return Ok(known);
        }
        let source = Source {
            path: self.path,
            settings: self.settings,
            deadline: self.options.deadline,
        };
        let answer = self.libraries.imports(name, &source)?;
        _ = self.imported.insert(name, answer);
        Ok(answer)
    }

    fn is_core_print(&mut self, node: NodeId) -> Result<bool> {
        if !self.is_core_name(node, PRINT) {
            return Ok(false);
        }
        let imported = self.imports(PRINT)?;
        if imported == Answer::Unknown {
            self.is_uncertain(AVOID_PRINT, node);
        }
        Ok(imported == Answer::No)
    }

    fn core_prefix(&self, node: NodeId) -> bool {
        let ast = self.ast;
        directives(ast).any(|directive| {
            matches!(ast.node(directive), Node::ImportDirective(import)
                if ast.string_value(import.uri).as_deref() == Some("dart:core")
                    && import.prefix.is_some_and(|prefix| ast.text(prefix) == ast.text(node)))
        })
    }

    fn imports_flutter(&self) -> bool {
        let ast = self.ast;
        directives(ast).any(|directive| {
            matches!(ast.node(directive), Node::ImportDirective(import)
                if ast.string_value(import.uri).is_some_and(|uri| uri.starts_with("package:flutter/")))
        })
    }

    fn is_debug_only(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let mut inner = node;
        while let Some(parent) = ast.parent(inner) {
            match ast.node(parent) {
                Node::IfStatement(statement) if statement.then_statement == inner => {
                    if self.is_core_name(statement.expression, "kDebugMode")
                        && self.imports_flutter()
                    {
                        return true;
                    }
                }
                Node::BlockFunctionBody(_) | Node::ExpressionFunctionBody(_) => return false,
                _ => {}
            }
            inner = parent;
        }
        false
    }

    fn print_call(&mut self, node: NodeId) -> Result<()> {
        const MESSAGE: &str = "Don't invoke 'print' in production code.";
        let ast = self.ast;
        let Node::MethodInvocation(call) = ast.node(node) else {
            return Ok(());
        };
        if !self.is_enabled(AVOID_PRINT) {
            return Ok(());
        }
        let is_core = match call.target {
            _ if self.is_debug_only(node) => false,
            None => call.operator.is_none() && self.is_core_print(call.method_name)?,
            Some(target) => ast.text(call.method_name) == "print" && self.core_prefix(target),
        };
        if is_core {
            self.report_node(AVOID_PRINT, call.method_name, MESSAGE);
        }
        let name = ast.text(call.method_name).trim_start_matches('_');
        if name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Ok(());
        }
        if let Node::ArgumentList(arguments) = ast.node(call.argument_list) {
            for &argument in ast.list(arguments.arguments) {
                if matches!(ast.node(argument), Node::SimpleIdentifier(_))
                    && self.is_core_print(argument)?
                {
                    self.report_node(AVOID_PRINT, argument, MESSAGE);
                }
            }
        }
        Ok(())
    }

    fn cascaded_add(&mut self, node: NodeId) {
        let ast = self.ast;
        let Node::MethodInvocation(call) = ast.node(node) else {
            return;
        };
        let is_all = match ast.text(call.method_name) {
            "add" => false,
            "addAll" => true,
            _ => return,
        };
        if call.target.is_some() {
            return;
        }
        let Some(Node::CascadeExpression(cascade)) = ast.parent(node).map(|id| ast.node(id)) else {
            return;
        };
        let Node::ArgumentList(arguments) = ast.node(call.argument_list) else {
            return;
        };
        let &[argument] = ast.list(arguments.arguments) else {
            return;
        };
        if ast.list(cascade.cascade_sections).first() != Some(&node)
            || !matches!(ast.node(cascade.target), Node::ListLiteral(_))
        {
            return;
        }
        let is_list = matches!(ast.node(argument), Node::ListLiteral(_));
        let (rule, message) = match (is_all, is_list) {
            (false, _) => (
                "prefer_inlined_adds",
                "The addition of a list item could be inlined.",
            ),
            (true, true) => (
                "prefer_inlined_adds",
                "The addition of multiple list items could be inlined.",
            ),
            (true, false) => (
                "prefer_spread_collections",
                "The addition of multiple elements could be inlined.",
            ),
        };
        self.report_node(rule, call.method_name, message);
    }

    fn map_from_iterable(&mut self, node: NodeId) {
        let ast = self.ast;
        let (ty, arguments) = match ast.node(node) {
            Node::MethodInvocation(call) if ast.text(call.method_name) == "fromIterable" => {
                let Some(target) = call.target else {
                    return;
                };
                (target, call.argument_list)
            }
            Node::InstanceCreationExpression(creation) => {
                let Node::ConstructorName(constructor) = ast.node(creation.constructor_name) else {
                    return;
                };
                let Node::NamedType(ty) = ast.node(constructor.ty) else {
                    return;
                };
                match (ty.import_prefix, constructor.name) {
                    (Some(prefix), None) if ast.lexeme(ty.name) == "fromIterable" => {
                        (prefix, creation.argument_list)
                    }
                    (None, Some(name)) if ast.text(name) == "fromIterable" => {
                        (constructor.ty, creation.argument_list)
                    }
                    _ => return,
                }
            }
            _ => return,
        };
        let is_map = match ast.node(ty) {
            Node::SimpleIdentifier(_) => ast.text(ty) == "Map",
            Node::NamedType(ty) => ast.lexeme(ty.name) == "Map",
            Node::ImportPrefixReference(prefix) => ast.lexeme(prefix.name) == "Map",
            _ => false,
        };
        if !is_map || self.resolve(node, "Map").is_some() {
            return;
        }
        let Node::ArgumentList(arguments) = ast.node(arguments) else {
            return;
        };
        let &[_, second, third] = ast.list(arguments.arguments) else {
            return;
        };
        let has = |name: &str| {
            [second, third]
                .into_iter()
                .any(|argument| self.is_simple_closure(argument, name))
        };
        if has("key") && has("value") {
            self.report_node(
                "prefer_for_elements_to_map_fromiterable",
                node,
                "Use 'for' elements when building maps from iterables.",
            );
        }
    }

    fn is_simple_closure(&self, argument: NodeId, name: &str) -> bool {
        let ast = self.ast;
        let Node::NamedArgument(argument) = ast.node(argument) else {
            return false;
        };
        let mut closure = argument.argument_expression;
        while let Node::ParenthesizedExpression(inner) = ast.node(closure) {
            closure = inner.expression;
        }
        let Node::FunctionExpression(function) = ast.node(closure) else {
            return false;
        };
        let Some(Node::FormalParameterList(parameters)) =
            function.parameters.map(|id| ast.node(id))
        else {
            return false;
        };
        let &[parameter] = ast.list(parameters.parameters) else {
            return false;
        };
        let is_optional = parameters.left_delimiter.is_some()
            && !matches!(ast.node(parameter), Node::RegularFormalParameter(parameter)
                if parameter.required_keyword.is_some());
        let is_simple = match ast.node(function.body) {
            Node::ExpressionFunctionBody(_) => true,
            Node::BlockFunctionBody(body) => match ast.node(body.block) {
                Node::Block(block) => matches!(ast.list(block.statements), &[only]
                    if matches!(ast.node(only), Node::ReturnStatement(_))),
                _ => false,
            },
            _ => false,
        };
        ast.lexeme(argument.name) == name && !is_optional && is_simple
    }

    fn unnecessary_this(&mut self, this: TokenId) {
        self.report_token("unnecessary_this", this, "Unnecessary 'this.' qualifier.");
    }

    fn this_qualifier(&mut self, target: NodeId, name: NodeId) -> Result<()> {
        let ast = self.ast;
        let Node::ThisExpression(this) = ast.node(target) else {
            return Ok(());
        };
        if !self.is_enabled("unnecessary_this") {
            return Ok(());
        }
        let text = ast.text(name);
        let object_member = OBJECT_MEMBERS.into_iter().find(|known| *known == text);
        let is_unnecessary = match self.resolve(target, text) {
            None => match object_member {
                Some(known) if self.imports(known)? == Answer::No => Some(true),
                _ => None,
            },
            Some(Declaration::Member(member, _)) => {
                self.is_member_of_extended_type(member, text)?.map(|is| !is)
            }
            Some(_) => Some(false),
        };
        match is_unnecessary {
            Some(true) => self.unnecessary_this(this.this_keyword),
            Some(false) => {}
            None => self.is_uncertain("unnecessary_this", target),
        }
        Ok(())
    }

    pub(super) fn is_uncertain(&mut self, rule: &'static str, node: NodeId) {
        if self.is_enabled(rule) {
            let line = self.ast.line(self.ast.offset(node));
            _ = self.uncertain.insert((rule, line));
        }
    }

    fn is_member_of_extended_type(&mut self, member: NodeId, name: &str) -> Result<Option<bool>> {
        Ok(match self.extended_member(member, name) {
            Membership::Known(is_member) => Some(is_member),
            Membership::Unknown => None,
            Membership::OfCoreType(class) => (self.imports(class)? == Answer::No).then(|| {
                CORE_TYPES
                    .get(class)
                    .is_some_and(|known| known.contains(name))
            }),
        })
    }

    fn extended_member(&self, member: NodeId, name: &str) -> Membership {
        let ast = self.ast;
        let owner = ast.parent(member).and_then(|body| ast.parent(body));
        let Some(Node::ExtensionDeclaration(extension)) = owner.map(|id| ast.node(id)) else {
            return Membership::Known(false);
        };
        let Some(Node::ExtensionOnClause(clause)) = extension.on_clause.map(|id| ast.node(id))
        else {
            return Membership::Unknown;
        };
        if OBJECT_MEMBERS.contains(&name) {
            return Membership::Known(true);
        }
        let mut extended = clause.extended_type;
        let parameters = match extension.type_parameters.map(|id| ast.node(id)) {
            Some(Node::TypeParameterList(list)) => ast.list(list.type_parameters),
            _ => &[],
        };
        for _ in 0..=parameters.len() {
            let named = match ast.node(extended) {
                Node::NamedType(named) => named,
                Node::GenericFunctionType(_) => return Membership::Known(name == "call"),
                _ => return Membership::Unknown,
            };
            if named.import_prefix.is_some() {
                return Membership::Unknown;
            }
            if named.question.is_some() {
                return Membership::Known(false);
            }
            let text = ast.lexeme(named.name);
            let bound = parameters.iter().find_map(|&id| match ast.node(id) {
                Node::TypeParameter(parameter) if ast.lexeme(parameter.name) == text => {
                    Some(parameter.bound)
                }
                _ => None,
            });
            match bound {
                Some(Some(bound)) => extended = bound,
                Some(None) => return Membership::Known(false),
                None => return self.has_member(text, name),
            }
        }
        Membership::Unknown
    }

    fn has_member(&self, class: &str, name: &str) -> Membership {
        let ast = self.ast;
        let Some(declaration) = scope::top_level(ast, class) else {
            return CORE_TYPES
                .get_key_value(class)
                .map_or(Membership::Unknown, |(class, _)| {
                    Membership::OfCoreType(class)
                });
        };
        let (body, is_whole) = match ast.node(declaration) {
            Node::ClassDeclaration(class) => (
                class.body,
                class.extends_clause.is_none()
                    && class.with_clause.is_none()
                    && class.implements_clause.is_none(),
            ),
            Node::EnumDeclaration(declaration) => (
                declaration.body,
                declaration.with_clause.is_none()
                    && declaration.implements_clause.is_none()
                    && name != "index",
            ),
            _ => return Membership::Unknown,
        };
        let member = match ast.node(body) {
            Node::BlockClassBody(body) => scope::member(ast, body.members, name),
            Node::BlockEnumBody(body) => scope::member(ast, body.members, name),
            _ => None,
        };
        let is_member = member.is_some_and(|member| match ast.node(member) {
            Node::FieldDeclaration(field) => field.static_keyword.is_none(),
            Node::MethodDeclaration(method) => method.modifier_keyword.is_none(),
            _ => false,
        });
        if is_member || is_whole {
            Membership::Known(is_member)
        } else {
            Membership::Unknown
        }
    }

    fn null_check_element(&mut self, node: NodeId) {
        let ast = self.ast;
        let Node::IfElement(element) = ast.node(node) else {
            return;
        };
        if self.language_version < NULL_AWARE_ELEMENTS || element.else_element.is_some() {
            return;
        }
        let is_checked = |value: NodeId| match element.case_clause {
            Some(clause) => self.is_null_checked_variable(clause, value),
            None => self.is_null_checked(element.expression, value),
        };
        let is_unnecessary = match ast.node(element.then_element) {
            Node::MapLiteralEntry(entry) => is_checked(entry.key) || is_checked(entry.value),
            _ => is_checked(element.then_element),
        };
        if is_unnecessary {
            self.report_token(
                "use_null_aware_elements",
                element.if_keyword,
                "Use the null-aware marker '?' rather than a null check via an 'if'.",
            );
        }
    }

    fn is_null_checked_variable(&self, clause: NodeId, value: NodeId) -> bool {
        let ast = self.ast;
        let Node::CaseClause(clause) = ast.node(clause) else {
            return false;
        };
        let value = match ast.node(value) {
            Node::SpreadElement(spread) => spread.expression,
            _ => value,
        };
        let Node::GuardedPattern(guarded) = ast.node(clause.guarded_pattern) else {
            return false;
        };
        if guarded.when_clause.is_some() {
            return false;
        }
        let Node::NullCheckPattern(check) = ast.node(guarded.pattern) else {
            return false;
        };
        matches!(ast.node(check.pattern), Node::DeclaredVariablePattern(variable)
            if matches!(ast.node(value), Node::SimpleIdentifier(_))
                && ast.text(value) == ast.lexeme(variable.name))
    }

    fn is_null_checked(&self, condition: NodeId, value: NodeId) -> bool {
        let ast = self.ast;
        let Node::BinaryExpression(condition) = ast.node(condition) else {
            return false;
        };
        if ast.kind(condition.operator) != TokenKind::BangEq {
            return false;
        }
        let mut checked = if self.is_null(condition.right_operand) {
            condition.left_operand
        } else if self.is_null(condition.left_operand) {
            condition.right_operand
        } else {
            return false;
        };
        while let Node::ParenthesizedExpression(inner) = ast.node(checked) {
            checked = inner.expression;
        }
        let value = match ast.node(value) {
            Node::SpreadElement(spread) => spread.expression,
            _ => value,
        };
        let (value, is_asserted) = match ast.node(value) {
            Node::PostfixExpression(expression)
                if ast.kind(expression.operator) == TokenKind::Bang =>
            {
                (expression.operand, true)
            }
            _ => (value, false),
        };
        if !matches!(ast.node(value), Node::SimpleIdentifier(_)) {
            return false;
        }
        let name = ast.text(value);
        let found = self.resolve(value, name);
        match ast.node(checked) {
            Node::SimpleIdentifier(_) if ast.text(checked) == name => {
                let is_local = matches!(
                    found,
                    Some(Declaration::Local(_) | Declaration::Parameter(_))
                );
                if is_local {
                    return !is_asserted;
                }
                is_asserted && !self.depends_on_type_parameters(value, found)
            }
            Node::PropertyAccess(access) => {
                is_asserted
                    && ast.text(access.property_name) == name
                    && access
                        .target
                        .is_some_and(|target| matches!(ast.node(target), Node::ThisExpression(_)))
                    && matches!(found, None | Some(Declaration::Member(..)))
            }
            Node::PrefixedIdentifier(access) => {
                is_asserted
                    && ast.text(access.identifier) == name
                    && matches!(found, Some(Declaration::Member(member, _))
                        if self.class_name(member) == Some(ast.text(access.prefix)))
            }
            _ => false,
        }
    }

    fn depends_on_type_parameters(&self, node: NodeId, found: Option<Declaration>) -> bool {
        let ast = self.ast;
        let mut class = node;
        while let Some(parent) = ast.parent(class) {
            class = parent;
            if matches!(
                ast.node(class),
                Node::ClassDeclaration(_)
                    | Node::MixinDeclaration(_)
                    | Node::ExtensionDeclaration(_)
            ) {
                break;
            }
        }
        let types: Vec<NodeId> = match found {
            Some(Declaration::Member(member, _)) => match ast.node(member) {
                Node::FieldDeclaration(field) => vec![field.fields],
                Node::MethodDeclaration(method) => method.return_type.into_iter().collect(),
                _ => Vec::new(),
            },
            Some(_) => return false,
            None => match ast.node(class) {
                Node::ClassDeclaration(class) => class
                    .extends_clause
                    .into_iter()
                    .chain(class.with_clause)
                    .collect(),
                Node::MixinDeclaration(mixin) => mixin.on_clause.into_iter().collect(),
                Node::ExtensionDeclaration(extension) => extension.on_clause.into_iter().collect(),
                _ => return false,
            },
        };
        let mut is_found = false;
        for ty in types {
            let ty = match ast.node(ty) {
                Node::VariableDeclarationList(list) => match list.ty {
                    Some(ty) => ty,
                    None => continue,
                },
                _ => ty,
            };
            scope::walk(ast, ty, &mut |node| {
                is_found |= matches!(ast.node(node), Node::NamedType(named)
                    if matches!(self.resolve(node, ast.lexeme(named.name)),
                        Some(Declaration::TypeParameter(_))));
            });
        }
        is_found
    }

    fn class_name(&self, member: NodeId) -> Option<&str> {
        let ast = self.ast;
        let class = ast.parent(ast.parent(member)?)?;
        let name = match ast.node(class) {
            Node::ClassDeclaration(class) => scope::name_of(ast, class.name_part)?,
            Node::EnumDeclaration(node) => scope::name_of(ast, node.name_part)?,
            Node::ExtensionTypeDeclaration(node) => scope::name_of(ast, node.name_part)?,
            Node::MixinDeclaration(mixin) => mixin.name,
            Node::ExtensionDeclaration(extension) => extension.name?,
            _ => return None,
        };
        Some(ast.lexeme(name))
    }

    fn function_variables(&mut self, node: NodeId, list: &VariableDeclarationList) {
        self.unused_variables(node, list);
        let ast = self.ast;
        let is_final = list
            .keyword
            .is_some_and(|keyword| ast.kind(keyword) == TokenKind::KwFinal);
        let is_local = ast.parent(node).is_some_and(|parent| {
            matches!(
                ast.node(parent),
                Node::VariableDeclarationStatement(_) | Node::ForPartsWithDeclarations(_)
            )
        });
        if !is_final && !is_local {
            return;
        }
        for &variable in ast.list(list.variables) {
            let Node::VariableDeclaration(declaration) = ast.node(variable) else {
                continue;
            };
            let is_function = declaration
                .initializer
                .is_some_and(|value| matches!(ast.node(value), Node::FunctionExpression(_)));
            if is_function && (is_final || !self.is_reassigned(variable, declaration.name)) {
                self.report_node(
                    "prefer_function_declarations_over_variables",
                    variable,
                    "Use a function declaration rather than a variable assignment to bind a function to a name.",
                );
            }
        }
    }

    fn is_reassigned(&self, variable: NodeId, name: TokenId) -> bool {
        let ast = self.ast;
        let mut root = variable;
        while let Some(parent) = ast.parent(root) {
            root = parent;
            if matches!(
                ast.node(root),
                Node::Block(_)
                    | Node::ForStatement(_)
                    | Node::ForElement(_)
                    | Node::SwitchStatement(_)
            ) {
                break;
            }
        }
        let text = ast.lexeme(name);
        let mut is_found = false;
        scope::walk(ast, root, &mut |node| {
            let is_write = match ast.node(node) {
                Node::SimpleIdentifier(_) => ast.text(node) == text && self.is_assigned(node),
                Node::AssignedVariablePattern(pattern) => ast.lexeme(pattern.name) == text,
                _ => false,
            };
            is_found |= is_write && self.resolve(node, text) == Some(Declaration::Local(name));
        });
        is_found
    }

    fn equality(&mut self, members: NodeList) {
        const RULE: &str = "hash_and_equals";
        let ast = self.ast;
        let mut equals = None;
        let mut hash_code = None;
        for &member in ast.list(members) {
            match ast.node(member) {
                Node::MethodDeclaration(method) => match ast.lexeme(method.name) {
                    "==" => equals = Some(method.name),
                    "hashCode" => hash_code = Some(method.name),
                    _ => {}
                },
                Node::FieldDeclaration(field) => {
                    if let Some(name) = self
                        .variable_names(field.fields)
                        .into_iter()
                        .find(|&name| ast.lexeme(name) == "hashCode")
                    {
                        hash_code = Some(name);
                    }
                }
                _ => {}
            }
        }
        match (equals, hash_code) {
            (Some(equals), None) => self.report_token(
                RULE,
                equals,
                "Missing a corresponding override of 'hashCode'.",
            ),
            (None, Some(hash_code)) => {
                self.report_token(RULE, hash_code, "Missing a corresponding override of '=='.");
            }
            _ => {}
        }
    }

    pub(super) fn formal_type(&self, node: NodeId) -> Option<NodeId> {
        let ty = self.declared_type(node)?;
        let is_inherited = matches!(self.ast.node(node), Node::SuperFormalParameter(_));
        (!is_inherited || !self.has_type_parameter(ty)).then_some(ty)
    }

    pub(super) fn declared_type(&self, node: NodeId) -> Option<NodeId> {
        let ast = self.ast;
        let list = ast.parent(node)?;
        let constructor = ast.parent(list)?;
        match ast.node(node) {
            Node::FieldFormalParameter(formal) => {
                if let Some(ty) = self.represented_type(constructor, formal.name) {
                    return Some(ty);
                }
                let field = self.field(constructor, formal.name)?;
                match ast.node(field.list) {
                    Node::VariableDeclarationList(list) => list.ty,
                    _ => None,
                }
            }
            Node::SuperFormalParameter(formal) => {
                let target = self.super_parameter(constructor, list, node, formal.name)?;
                match ast.node(target) {
                    Node::RegularFormalParameter(target) => {
                        target.ty.filter(|_| target.function_typed_suffix.is_none())
                    }
                    Node::FieldFormalParameter(formal) if formal.ty.is_some() => formal.ty,
                    Node::SuperFormalParameter(formal) if formal.ty.is_some() => formal.ty,
                    _ => self.declared_type(target),
                }
            }
            _ => None,
        }
    }

    fn has_type_parameter(&self, ty: NodeId) -> bool {
        let ast = self.ast;
        let mut token = ast.begin(ty);
        let end = ast.end(ty);
        loop {
            let resolved = self.resolve(ty, ast.lexeme(token));
            if matches!(resolved, Some(Declaration::TypeParameter(_))) {
                return true;
            }
            if token == end {
                return false;
            }
            token = ast.next(token);
        }
    }

    fn represented_type(&self, constructor: NodeId, name: TokenId) -> Option<NodeId> {
        let ast = self.ast;
        let owner = ast.node(ast.parent(ast.parent(constructor)?)?);
        let Node::ExtensionTypeDeclaration(declaration) = owner else {
            return None;
        };
        let Node::PrimaryConstructorDeclaration(primary) = ast.node(declaration.name_part) else {
            return None;
        };
        self.parameters(Some(primary.formal_parameters))
            .iter()
            .find(|field| ast.lexeme(field.name) == ast.lexeme(name) && !field.is_function)?
            .ty
    }

    fn field(&self, constructor: NodeId, name: TokenId) -> Option<Field> {
        let ast = self.ast;
        let members = match ast.node(ast.parent(constructor)?) {
            Node::BlockClassBody(body) => body.members,
            Node::BlockEnumBody(body) => body.members,
            _ => return None,
        };
        self.fields(members)
            .into_iter()
            .find(|field| ast.lexeme(field.name) == ast.lexeme(name))
    }

    fn super_parameter(
        &self,
        constructor: NodeId,
        list: NodeId,
        node: NodeId,
        name: TokenId,
    ) -> Option<NodeId> {
        let ast = self.ast;
        let Node::ClassDeclaration(class) = ast.node(ast.parent(ast.parent(constructor)?)?) else {
            return None;
        };
        let Node::ExtendsClause(clause) = ast.node(class.extends_clause?) else {
            return None;
        };
        let Node::NamedType(superclass) = ast.node(clause.superclass) else {
            return None;
        };
        if superclass.import_prefix.is_some() {
            return None;
        }
        let superclass = scope::top_level(ast, ast.lexeme(superclass.name))?;
        let Node::ClassDeclaration(superclass) = ast.node(superclass) else {
            return None;
        };
        let Node::BlockClassBody(body) = ast.node(superclass.body) else {
            return None;
        };
        let Node::ConstructorDeclaration(constructor) = ast.node(constructor) else {
            return None;
        };
        let target = ast
            .list(constructor.initializers)
            .iter()
            .find_map(|&initializer| match ast.node(initializer) {
                Node::SuperConstructorInvocation(call) => call.constructor_name,
                _ => None,
            })
            .map(|name| ast.text(name));
        let parameters = ast.list(body.members).iter().find_map(|&member| {
            let Node::ConstructorDeclaration(constructor) = ast.node(member) else {
                return None;
            };
            (constructor.name.map(|name| ast.lexeme(name)) == target)
                .then_some(constructor.parameters)
        })?;
        let (Node::FormalParameterList(from), Node::FormalParameterList(to)) =
            (ast.node(list), ast.node(parameters))
        else {
            return None;
        };
        if self.is_named_parameter(node) {
            return ast.list(to.parameters).iter().copied().find(|&parameter| {
                self.is_named_parameter(parameter)
                    && self
                        .parameter_name(parameter)
                        .is_some_and(|found| ast.lexeme(found) == ast.lexeme(name))
            });
        }
        let index = ast
            .list(from.parameters)
            .iter()
            .filter(|&&parameter| {
                matches!(ast.node(parameter), Node::SuperFormalParameter(_))
                    && !self.is_named_parameter(parameter)
            })
            .position(|&parameter| parameter == node)?;
        ast.list(to.parameters)
            .iter()
            .copied()
            .filter(|&parameter| !self.is_named_parameter(parameter))
            .nth(index)
    }

    fn is_named_parameter(&self, node: NodeId) -> bool {
        match self.ast.node(node) {
            Node::RegularFormalParameter(parameter) => parameter.kind.is_named(),
            Node::FieldFormalParameter(parameter) => parameter.kind.is_named(),
            Node::SuperFormalParameter(parameter) => parameter.kind.is_named(),
            _ => false,
        }
    }

    fn parameter_name(&self, node: NodeId) -> Option<TokenId> {
        match self.ast.node(node) {
            Node::RegularFormalParameter(parameter) => parameter.name,
            Node::FieldFormalParameter(parameter) => Some(parameter.name),
            Node::SuperFormalParameter(parameter) => Some(parameter.name),
            _ => None,
        }
    }

    fn typed_formal(&mut self, node: NodeId) {
        let ast = self.ast;
        let field = match ast.node(node) {
            Node::FieldFormalParameter(formal) if formal.function_typed_suffix.is_none() => {
                formal.ty.map(|ty| (ty, Some(formal.name)))
            }
            Node::SuperFormalParameter(formal) if formal.function_typed_suffix.is_none() => {
                formal.ty.map(|ty| (ty, None))
            }
            _ => return,
        };
        let Some((ty, field)) = field else {
            return;
        };
        let declared = match self.formal_type(node) {
            Some(declared) => Some(self.type_text(declared)),
            None => field.and_then(|name| {
                let constructor = ast.parent(ast.parent(node)?)?;
                self.field_type(&self.field(constructor, name)?)
            }),
        };
        if declared.is_none() {
            self.is_uncertain("type_init_formals", node);
        }
        if declared == Some(self.type_text(ty)) {
            self.report_node(
                "type_init_formals",
                ty,
                "Don't needlessly type annotate initializing formals.",
            );
        }
    }

    fn fields(&self, members: NodeList) -> Vec<Field> {
        let ast = self.ast;
        let mut fields = Vec::new();
        for &member in ast.list(members) {
            let Node::FieldDeclaration(declaration) = ast.node(member) else {
                continue;
            };
            let Node::VariableDeclarationList(list) = ast.node(declaration.fields) else {
                continue;
            };
            for &variable in ast.list(list.variables) {
                if let Node::VariableDeclaration(variable) = ast.node(variable) {
                    fields.push(Field {
                        name: variable.name,
                        list: declaration.fields,
                        initializer: variable.initializer,
                        is_static: declaration.static_keyword.is_some(),
                    });
                }
            }
        }
        fields
    }

    fn field_type(&self, field: &Field) -> Option<String> {
        let ast = self.ast;
        let Node::VariableDeclarationList(list) = ast.node(field.list) else {
            return None;
        };
        if let Some(ty) = list.ty {
            return Some(self.type_text(ty));
        }
        if self.has_supertypes(field) {
            return None;
        }
        let Some(value) = field.initializer else {
            return Some("dynamic".to_owned());
        };
        let ty = match ast.node(value) {
            Node::IntegerLiteral(_) => "int",
            Node::DoubleLiteral(_) => "double",
            Node::BooleanLiteral(_) => "bool",
            Node::NullLiteral(_) => "dynamic",
            _ if ast.is_string_literal(value) => "String",
            _ => return None,
        };
        Some(ty.to_owned())
    }

    fn has_supertypes(&self, field: &Field) -> bool {
        let ast = self.ast;
        let owner = ast.parent(field.list);
        let owner = owner.and_then(|field| ast.parent(ast.parent(field)?));
        match owner.map(|owner| ast.node(owner)) {
            Some(Node::ClassDeclaration(class)) => {
                class.extends_clause.is_some()
                    || class.with_clause.is_some()
                    || class.implements_clause.is_some()
            }
            Some(Node::MixinDeclaration(mixin)) => {
                mixin.on_clause.is_some() || mixin.implements_clause.is_some()
            }
            Some(Node::EnumDeclaration(declaration)) => {
                declaration.with_clause.is_some() || declaration.implements_clause.is_some()
            }
            _ => false,
        }
    }

    fn type_text(&self, ty: NodeId) -> String {
        let ast = self.ast;
        let mut token = ast.begin(ty);
        let end = ast.end(ty);
        let mut text = ast.lexeme(token).to_owned();
        while token != end {
            token = ast.next(token);
            text.push(' ');
            text.push_str(ast.lexeme(token));
        }
        text
    }

    fn wrapped_fields(&mut self, members: NodeList) {
        let ast = self.ast;
        let fields = self.fields(members);
        let find = |name: &str| fields.iter().find(|field| ast.lexeme(field.name) == name);
        for &member in ast.list(members) {
            let Node::MethodDeclaration(getter) = ast.node(member) else {
                continue;
            };
            if !self.is_getter(getter.property_keyword) || !ast.list(getter.metadata).is_empty() {
                continue;
            }
            let name = ast.lexeme(getter.name);
            let is_simple = self.only_expression(getter.body).is_some_and(|value| {
                matches!(ast.node(value), Node::SimpleIdentifier(_))
                    && is_private(ast.text(value))
                    && find(ast.text(value)).is_some()
            });
            if !is_simple {
                continue;
            }
            let is_simple_setter = |member: NodeId| {
                let Node::MethodDeclaration(setter) = ast.node(member) else {
                    return Some(false);
                };
                let is_setter = setter
                    .property_keyword
                    .is_some_and(|keyword| ast.kind(keyword) == TokenKind::KwSet);
                if !is_setter
                    || ast.lexeme(setter.name) != name
                    || !ast.list(setter.metadata).is_empty()
                {
                    return Some(false);
                }
                let Some(Node::AssignmentExpression(assignment)) =
                    self.only_expression(setter.body).map(|id| ast.node(id))
                else {
                    return Some(false);
                };
                let [parameter] = &self.parameters(setter.parameters)[..] else {
                    return Some(false);
                };
                let target = ast.text(assignment.left_hand_side);
                let source = ast.text(assignment.right_hand_side);
                let is_plain = ast.kind(assignment.operator) == TokenKind::Eq
                    && ast.lexeme(parameter.name) == source
                    && target != source
                    && !(source == "_" && self.language_version >= WILDCARDS);
                let Some(field) = find(target).filter(|_| is_plain) else {
                    return Some(false);
                };
                let ty = match parameter.ty {
                    Some(ty) => self.type_text(ty),
                    None if self.has_supertypes(field) => return None,
                    None => "dynamic".to_owned(),
                };
                Some(self.field_type(field)? == ty)
            };
            let setters = ast.list(members).iter().copied().map(is_simple_setter);
            let setters: Vec<Option<bool>> = setters.collect();
            if setters.contains(&None) {
                self.is_uncertain("unnecessary_getters_setters", member);
            }
            if setters.contains(&Some(true)) {
                self.report_token(
                    "unnecessary_getters_setters",
                    getter.name,
                    "Unnecessary use of getter and setter to wrap a field.",
                );
            }
        }
    }

    fn only_expression(&self, body: NodeId) -> Option<NodeId> {
        let ast = self.ast;
        match ast.node(body) {
            Node::ExpressionFunctionBody(body) => Some(body.expression),
            Node::BlockFunctionBody(body) => {
                let Node::Block(block) = ast.node(body.block) else {
                    return None;
                };
                let &[only] = ast.list(block.statements) else {
                    return None;
                };
                match ast.node(only) {
                    Node::ReturnStatement(statement) => statement.expression,
                    Node::ExpressionStatement(statement) => Some(statement.expression),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn recursive_getter(&mut self, getter: NodeId, name: TokenId, body: NodeId) {
        let ast = self.ast;
        let text = ast.lexeme(name);
        let is_extension = ast
            .parent(getter)
            .and_then(|body| ast.parent(body))
            .is_some_and(|parent| matches!(ast.node(parent), Node::ExtensionDeclaration(_)));
        let mut found = Vec::new();
        scope::walk(ast, body, &mut |node| {
            if !matches!(ast.node(node), Node::SimpleIdentifier(_)) || ast.text(node) != text {
                return;
            }
            let Some(parent) = ast.parent(node) else {
                return;
            };
            let qualifier = match ast.node(parent) {
                Node::PropertyAccess(access) if access.property_name == node => {
                    if ast.kind(access.operator) == TokenKind::PeriodPeriod {
                        return;
                    }
                    access.target
                }
                Node::MethodInvocation(call)
                    if call.method_name == node && call.target.is_some() =>
                {
                    call.target
                }
                Node::PropertyAccess(_) | Node::PrefixedIdentifier(_) => return,
                _ => None,
            };
            let is_recursive = match qualifier {
                Some(target) => {
                    !is_extension
                        && matches!(ast.node(target), Node::ThisExpression(_))
                        && !self.is_assigned(parent)
                }
                None => {
                    !self.is_assigned(node)
                        && matches!(self.resolve_reference(node),
                            Some(Declaration::Member(found, _) | Declaration::TopLevel(found, _))
                                if found == getter)
                }
            };
            if is_recursive {
                found.push(node);
            }
        });
        for node in found {
            self.report_node(
                "recursive_getters",
                node,
                format!("The getter '{text}' recursively returns itself."),
            );
        }
    }

    pub(super) fn parameters(&self, list: Option<NodeId>) -> Vec<Parameter> {
        let ast = self.ast;
        let Some(Node::FormalParameterList(list)) = list.map(|id| ast.node(id)) else {
            return Vec::new();
        };
        ast.list(list.parameters)
            .iter()
            .filter_map(|&parameter| match ast.node(parameter) {
                Node::RegularFormalParameter(parameter) => Some(Parameter {
                    name: parameter.name?,
                    ty: parameter.ty,
                    is_function: parameter.function_typed_suffix.is_some(),
                    is_named: parameter.kind.is_named(),
                }),
                _ => None,
            })
            .collect()
    }

    fn initializing_formals(&mut self, node: NodeId) {
        let ast = self.ast;
        let (initializers, body, list, root) = match ast.node(node) {
            Node::ConstructorDeclaration(constructor) if constructor.factory_keyword.is_none() => (
                constructor.initializers,
                constructor.body,
                constructor.parameters,
                node,
            ),
            Node::PrimaryConstructorBody(primary) => {
                let (Some(list), Some(root)) =
                    (scope::primary_constructor(ast, node), ast.parent(node))
                else {
                    return;
                };
                (primary.initializers, primary.body, list, root)
            }
            _ => return,
        };
        let constructor_body = body;
        let Some(body) = ast.parent(node) else {
            return;
        };
        let is_extension_type = ast
            .parent(body)
            .is_some_and(|parent| matches!(ast.node(parent), Node::ExtensionTypeDeclaration(_)));
        let members = match ast.node(body) {
            Node::BlockClassBody(body) => body.members,
            Node::BlockEnumBody(body) => body.members,
            _ => return,
        };
        if is_extension_type {
            return;
        }
        let mut candidates = Vec::new();
        for &initializer in ast.list(initializers) {
            if let Node::ConstructorFieldInitializer(field) = ast.node(initializer) {
                candidates.push((initializer, field.field_name, field.expression));
            }
        }
        if let Node::BlockFunctionBody(body) = ast.node(constructor_body)
            && let Node::Block(block) = ast.node(body.block)
        {
            for &statement in ast.list(block.statements) {
                if let Node::ExpressionStatement(statement) = ast.node(statement)
                    && let Node::AssignmentExpression(assignment) = ast.node(statement.expression)
                    && let Node::PropertyAccess(access) = ast.node(assignment.left_hand_side)
                    && access
                        .target
                        .is_some_and(|target| matches!(ast.node(target), Node::ThisExpression(_)))
                {
                    candidates.push((
                        statement.expression,
                        access.property_name,
                        assignment.right_hand_side,
                    ));
                }
            }
        }
        if candidates.is_empty() {
            return;
        }
        let fields = self.fields(members);
        let parameters = self.parameters(Some(list));
        for (assignment, field, value) in candidates {
            if !matches!(ast.node(value), Node::SimpleIdentifier(_)) {
                continue;
            }
            let (field, value) = (ast.text(field), ast.text(value));
            let Some(parameter) = parameters
                .iter()
                .find(|parameter| ast.lexeme(parameter.name) == value)
            else {
                continue;
            };
            let has_same_name = if is_private(field) {
                self.language_version >= PRIVATE_NAMED_PARAMETERS
                    && parameter.is_named
                    && field.strip_prefix('_') == Some(value)
            } else {
                field == value
            };
            let Some(field) = fields
                .iter()
                .find(|found| !found.is_static && ast.lexeme(found.name) == field)
            else {
                continue;
            };
            if !has_same_name || self.uses(root, parameter.name) != 1 {
                continue;
            }
            let fits = self.fits(parameter, field);
            if fits.is_none() {
                self.is_uncertain("prefer_initializing_formals", assignment);
            }
            if fits == Some(true) {
                self.report_node(
                    "prefer_initializing_formals",
                    assignment,
                    "Use an initializing formal to assign a parameter to a field.",
                );
            }
        }
    }

    fn fits(&self, parameter: &Parameter, field: &Field) -> Option<bool> {
        let is_dynamic =
            !parameter.is_function && parameter.ty.is_none_or(|ty| self.ast.text(ty) == "dynamic");
        if !is_dynamic {
            return Some(true);
        }
        let ty = self.field_type(field)?;
        Some(matches!(ty.as_str(), "dynamic" | "Object ?"))
    }
}
