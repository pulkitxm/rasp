use std::collections::{HashMap, HashSet};

use super::Linter;
use super::bindings::is_written;
use super::comments;
use super::declarations::{Field, Parameter};
use super::libraries::{Answer, CORE_TYPES, OBJECT_MEMBERS, PRINT, Prefixes, Source, tracked};
use super::names::is_just_underscores;
use super::rules::directives;
use super::scope::{self, Declaration};
use super::types::{Formal, Type};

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

const RECURSIVE_GETTERS: &str = "recursive_getters";
const FORMALS: &str = "prefer_initializing_formals";
const FUNCTION_VARIABLES: &str = "prefer_function_declarations_over_variables";
const WILDCARD_USES: &str = "no_wildcard_variable_uses";

impl<'a> Linter<'a> {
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
                    if self
                        .declaring_parameter(class.name_part, "hashCode")
                        .is_none()
                    {
                        self.equality(body.members);
                    }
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
                    self.recursive_getter(node, method.name, method.return_type, method.body)?;
                }
            }
            Node::FunctionDeclaration(function) => {
                if self.is_getter(function.property_keyword) {
                    self.recursive_getter(
                        node,
                        function.name,
                        function.return_type,
                        function.function_expression,
                    )?;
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
        scope::resolve(self.ast, node, name, self.has_wildcards(), self.index())
            .or_else(|| self.top_level_or_prefix(name))
    }

    fn has_wildcards(&self) -> bool {
        self.language_version >= WILDCARDS
    }

    fn top_level_or_prefix(&self, name: &str) -> Option<Declaration> {
        let found = self.shared_names().get(name).copied();
        found.or_else(|| {
            let is_prefix = self.prefixes().contains_key(name);
            is_prefix.then_some(Declaration::Prefix)
        })
    }

    fn prefixes(&self) -> &Prefixes {
        self.prefixes.get_or_init(|| {
            let is_part = directives(self.ast)
                .any(|directive| matches!(self.ast.node(directive), Node::PartOfDirective(_)));
            if is_part {
                self.libraries.prefixes(self.path, self.settings)
            } else {
                Prefixes::new()
            }
        })
    }

    fn own_prefixes(&self) -> &Prefixes {
        self.own_prefixes.get_or_init(|| {
            let ast = self.ast;
            let mut found = Prefixes::new();
            for directive in directives(ast) {
                if let Node::ImportDirective(import) = ast.node(directive)
                    && let Some(prefix) = import.prefix
                {
                    let uris = found.entry(ast.text(prefix).to_owned()).or_default();
                    _ = uris.insert(ast.string_value(import.uri).unwrap_or_default());
                }
            }
            found
        })
    }

    fn uris_of(&self, prefix: &str) -> Option<&HashSet<String>> {
        let own = self.own_prefixes().get(prefix);
        own.or_else(|| self.prefixes().get(prefix))
    }

    pub(super) fn is_import(&self, prefix: &str, uri: &str) -> bool {
        self.uris_of(prefix)
            .is_some_and(|found| found.contains(uri))
    }

    fn shared_names(&self) -> &scope::Names<'_> {
        self.names.get_or_init(|| scope::shared_names(self.ast))
    }

    pub(super) fn top_level(&self, name: &str) -> Option<NodeId> {
        match self.shared_names().get(name)? {
            Declaration::TopLevel(node, _) => Some(*node),
            _ => None,
        }
    }

    fn resolve_reference(&self, identifier: NodeId) -> Option<Declaration> {
        if !scope::is_reference(self.ast, identifier) {
            return None;
        }
        self.resolve(identifier, self.ast.text(identifier))
    }

    fn wildcard_use(&mut self, node: NodeId) {
        if self.language_version >= WILDCARDS || !is_just_underscores(self.ast.text(node)) {
            return;
        }
        if let Some(Declaration::Local(_) | Declaration::Parameter(_)) =
            self.resolve_reference(node)
        {
            self.report_node(
                WILDCARD_USES,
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
        if !self.is_enabled(RULE) {
            return;
        }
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
        let documented = match ast.node(owner) {
            Node::PrimaryConstructorDeclaration(_) => self.primary_body(owner),
            Node::FunctionExpression(_) => ast.parent(owner),
            _ => Some(owner),
        };
        let body = match ast.node(owner) {
            Node::PrimaryConstructorDeclaration(_) => {
                documented.and_then(|body| match ast.node(body) {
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
            if is_primary && matches!(ast.node(parameter), Node::FieldFormalParameter(_))
                || self.is_declaring(parameter)
            {
                continue;
            }
            if let Some(name) = self.parameter_name(parameter)
                && self.is_long_underscore(name)
                && !body.is_some_and(|body| {
                    self.is_used(body, name)
                        || documented.is_some_and(|node| self.is_documented(node, name))
                })
            {
                self.report_token(RULE, name, "Unnecessary use of multiple underscores.");
            }
        }
    }

    fn is_documented(&self, node: NodeId, name: TokenId) -> bool {
        let ast = self.ast;
        let name = ast.lexeme(name);
        comments::of(ast, node).is_some_and(|doc| {
            comments::references(&ast.source, &doc)
                .iter()
                .any(|&(start, end)| ast.source.get(start as usize..end as usize) == Some(name))
        })
    }

    pub(super) fn documented_wildcards(&mut self, node: NodeId, doc: &comments::Doc) {
        if self.language_version >= WILDCARDS || !self.is_enabled(WILDCARD_USES) {
            return;
        }
        let ast = self.ast;
        let list = match ast.node(node) {
            Node::MethodDeclaration(method) => method.parameters,
            Node::ConstructorDeclaration(constructor) => Some(constructor.parameters),
            Node::FunctionDeclaration(function) => match ast.node(function.function_expression) {
                Node::FunctionExpression(function) => function.parameters,
                _ => None,
            },
            _ => None,
        };
        let names: Vec<&str> = self
            .parameters(list)
            .iter()
            .map(|parameter| ast.lexeme(parameter.name))
            .filter(|name| is_just_underscores(name))
            .collect();
        if names.is_empty() {
            return;
        }
        for (start, end) in comments::references(&ast.source, doc) {
            if ast
                .source
                .get(start as usize..end as usize)
                .is_some_and(|name| names.contains(&name))
            {
                self.report(
                    WILDCARD_USES,
                    start,
                    end,
                    "The referenced identifier is a wildcard.",
                );
            }
        }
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

    pub(super) fn is_used(&self, root: NodeId, name: TokenId) -> bool {
        self.uses(root, name) > 0
    }

    pub(super) fn is_core_name(&self, node: NodeId, name: &str) -> bool {
        self.ast.text(node) == name && self.resolve_reference(node).is_none()
    }

    pub(super) fn imports(&self, name: &'static str) -> Result<Answer> {
        self.imports_as(name, None)
    }

    pub(super) fn is_replaced(&self, name: &str) -> bool {
        tracked(name).is_some_and(|name| matches!(self.imports(name), Ok(Answer::Yes)))
    }

    pub(super) fn is_replaced_in(&self, prefix: &'a str, name: &str) -> bool {
        let is_shared = self.uris_of(prefix).is_some_and(|uris| uris.len() > 1);
        is_shared
            && tracked(name)
                .is_some_and(|name| matches!(self.imports_as(name, Some(prefix)), Ok(Answer::Yes)))
    }

    pub(super) fn core_type(&self, name: &str) -> Option<&'static str> {
        let (name, _) = CORE_TYPES.get_key_value(name)?;
        (!self.is_replaced(name)).then_some(name)
    }

    pub(super) fn imports_as(&self, name: &'static str, prefix: Option<&'a str>) -> Result<Answer> {
        if let Some(&known) = self.imported.borrow().get(&(name, prefix)) {
            return Ok(known);
        }
        let source = Source {
            path: self.path,
            settings: self.settings,
            deadline: self.options.deadline,
        };
        let answer = self.libraries.imports(name, prefix, &source)?;
        _ = self.imported.borrow_mut().insert((name, prefix), answer);
        Ok(answer)
    }

    pub(super) fn is_core_print(&mut self, node: NodeId) -> Result<bool> {
        if !self.is_core_name(node, PRINT) {
            return Ok(false);
        }
        let imported = self.imports(PRINT)?;
        if imported == Answer::Unknown {
            self.mark_uncertain(AVOID_PRINT, node);
        }
        Ok(imported == Answer::No)
    }

    fn is_print_of_core(&mut self, target: NodeId) -> bool {
        let ast = self.ast;
        let is_prefix = matches!(ast.node(target), Node::SimpleIdentifier(_))
            && matches!(self.resolve_reference(target), Some(Declaration::Prefix));
        if !is_prefix {
            return false;
        }
        let uris = self.uris_of(ast.text(target));
        let is_core = uris.is_some_and(|uris| uris.contains("dart:core"));
        let is_shared = uris.is_some_and(|uris| uris.len() > 1);
        if is_core && is_shared {
            self.mark_uncertain(AVOID_PRINT, target);
        }
        is_core && !is_shared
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
                        && (self.imports_flutter()
                            || self.libraries.reaches_flutter(self.path, self.settings))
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
            Some(target) => ast.text(call.method_name) == "print" && self.is_print_of_core(target),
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
        if !is_map || self.resolve(node, "Map").is_some() || self.is_replaced("Map") {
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

    fn is_static(&self, member: NodeId) -> bool {
        match self.ast.node(member) {
            Node::EnumConstantDeclaration(_) => true,
            Node::FieldDeclaration(field) => field.static_keyword.is_some(),
            Node::MethodDeclaration(method) => method
                .modifier_keyword
                .is_some_and(|keyword| self.ast.kind(keyword) == TokenKind::KwStatic),
            _ => false,
        }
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
        let is_wildcard = text == "_" && self.has_wildcards();
        if !is_wildcard && scope::is_in_values_of_own_loop(ast, target, text, self.index()) {
            return Ok(());
        }
        let object_member = OBJECT_MEMBERS.into_iter().find(|known| *known == text);
        let found = scope::resolve_this(ast, target, text, is_wildcard, self.index())
            .or_else(|| self.top_level_or_prefix(text));
        let is_unnecessary = match found {
            None => match object_member {
                Some(known) if self.imports(known)? == Answer::No => Some(true),
                _ => None,
            },
            Some(Declaration::Member(member, _)) if self.is_static(member) => Some(false),
            Some(Declaration::Member(member, _)) => {
                self.is_member_of_extended_type(member, text)?.map(|is| !is)
            }
            Some(_) => Some(false),
        };
        match is_unnecessary {
            Some(true) => self.unnecessary_this(this.this_keyword),
            Some(false) => {}
            None => self.mark_uncertain("unnecessary_this", target),
        }
        Ok(())
    }

    pub(super) fn mark_uncertain(&mut self, rule: &'static str, node: NodeId) {
        self.mark_uncertain_at(rule, self.start(node));
    }

    pub(super) fn mark_uncertain_token(&mut self, rule: &'static str, token: TokenId) {
        self.mark_uncertain_at(rule, self.ast.token(token).offset);
    }

    fn mark_uncertain_at(&mut self, rule: &'static str, offset: u32) {
        if self.is_enabled(rule) {
            _ = self.uncertain.insert((rule, self.ast.line(offset)));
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
            if (text, name) == ("Function", "call") {
                return Membership::Known(true);
            }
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
        let Some(declaration) = self.top_level(class) else {
            return CORE_TYPES
                .get_key_value(class)
                .map_or(Membership::Unknown, |(class, _)| {
                    Membership::OfCoreType(class)
                });
        };
        let is_whole = match ast.node(declaration) {
            Node::ClassDeclaration(class) => {
                class.extends_clause.is_none()
                    && class.with_clause.is_none()
                    && class.implements_clause.is_none()
            }
            Node::EnumDeclaration(declaration) => {
                declaration.with_clause.is_none()
                    && declaration.implements_clause.is_none()
                    && name != "index"
            }
            _ => return Membership::Unknown,
        };
        let member = self.member_named(declaration, name);
        let name_part = match ast.node(declaration) {
            Node::ClassDeclaration(class) => class.name_part,
            Node::EnumDeclaration(declaration) => declaration.name_part,
            _ => return Membership::Unknown,
        };
        if self.declaring_parameter(name_part, name).is_some() {
            return Membership::Known(true);
        }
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

    pub(super) fn is_null_checked_variable(&self, clause: NodeId, value: NodeId) -> bool {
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

    pub(super) fn is_null_checked(&self, condition: NodeId, value: NodeId) -> bool {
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
        types.into_iter().any(|ty| match ast.node(ty) {
            Node::VariableDeclarationList(list) => {
                list.ty.is_some_and(|ty| self.has_type_parameter(ty))
            }
            _ => self.has_type_parameter(ty),
        })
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
        if !is_final && !is_local || !self.is_enabled(FUNCTION_VARIABLES) {
            return;
        }
        for &variable in ast.list(list.variables) {
            let Node::VariableDeclaration(declaration) = ast.node(variable) else {
                continue;
            };
            let is_function = declaration
                .initializer
                .is_some_and(|value| matches!(ast.node(value), Node::FunctionExpression(_)));
            if is_function && (is_final || !self.bindings().is_changed(declaration.name)) {
                self.report_node(
                    FUNCTION_VARIABLES,
                    variable,
                    "Use a function declaration rather than a variable assignment to bind a function to a name.",
                );
            }
        }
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

    fn typed_formal(&mut self, node: NodeId) {
        const RULE: &str = "type_init_formals";
        let (ty, suffix) = match self.ast.node(node) {
            Node::FieldFormalParameter(formal) => (formal.ty, formal.function_typed_suffix),
            Node::SuperFormalParameter(formal) => (formal.ty, formal.function_typed_suffix),
            _ => return,
        };
        let Some(ty) = ty.filter(|_| suffix.is_none()) else {
            return;
        };
        let is_same = match self.formal(node) {
            Formal::Known(declared) => self.same_type(declared, Type::Written(ty)),
            Formal::Public | Formal::Elsewhere | Formal::Unknown => None,
        };
        match is_same {
            Some(true) => self.report_node(
                RULE,
                ty,
                "Don't needlessly type annotate initializing formals.",
            ),
            Some(false) => {}
            None => self.mark_uncertain(RULE, node),
        }
    }

    fn wrapped_fields(&mut self, members: NodeList) {
        const RULE: &str = "unnecessary_getters_setters";
        if !self.is_enabled(RULE) {
            return;
        }
        let ast = self.ast;
        let fields = self.fields(members);
        let mut fields_by_name = HashMap::new();
        for field in &fields {
            _ = fields_by_name
                .entry(ast.lexeme(field.name))
                .or_insert(field);
        }
        let find = |name: &str| fields_by_name.get(name).copied();
        let mut setters_by_name: HashMap<&str, Vec<NodeId>> = HashMap::new();
        for &member in ast.list(members) {
            if let Node::MethodDeclaration(setter) = ast.node(member)
                && setter
                    .property_keyword
                    .is_some_and(|keyword| ast.kind(keyword) == TokenKind::KwSet)
                && ast.list(setter.metadata).is_empty()
            {
                let setters = setters_by_name.entry(ast.lexeme(setter.name));
                setters.or_default().push(member);
            }
        }
        for &member in ast.list(members) {
            let Node::MethodDeclaration(getter) = ast.node(member) else {
                continue;
            };
            if !self.is_getter(getter.property_keyword) || !ast.list(getter.metadata).is_empty() {
                continue;
            }
            let name = ast.lexeme(getter.name);
            let is_simple = self.only_expression(getter.body).is_some_and(|only| {
                let value = only.value();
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
                let Some(Node::AssignmentExpression(assignment)) = self
                    .only_expression(setter.body)
                    .map(|only| ast.node(only.value()))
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
                let is_inherited = parameter.ty.is_none() && self.can_inherit_a_type(field, name);
                if parameter.is_function || is_inherited {
                    return None;
                }
                let ty = parameter.ty.map_or(Type::DYNAMIC, Type::Written);
                match self.field_type(field) {
                    Formal::Known(declared) => self.same_type(declared, ty),
                    Formal::Public | Formal::Elsewhere | Formal::Unknown => None,
                }
            };
            let setters = setters_by_name.get(name).into_iter().flatten().copied();
            let setters: Vec<Option<bool>> = setters.map(is_simple_setter).collect();
            if setters.contains(&None) {
                self.mark_uncertain(RULE, member);
            }
            if setters.contains(&Some(true)) {
                self.report_token(
                    RULE,
                    getter.name,
                    "Unnecessary use of getter and setter to wrap a field.",
                );
            }
        }
    }

    fn depends_on_owner(&self, ty: NodeId) -> bool {
        let ast = self.ast;
        let mut is_found = false;
        scope::walk(ast, ty, &mut |node| {
            is_found |= matches!(ast.node(node), Node::NamedType(named)
                if matches!(self.resolve(node, ast.lexeme(named.name)),
                    Some(Declaration::TypeParameter(parameter))
                        if ast.token(parameter).offset < ast.offset(ty)));
        });
        is_found
    }

    fn recursive_getter(
        &mut self,
        getter: NodeId,
        name: TokenId,
        ty: Option<NodeId>,
        body: NodeId,
    ) -> Result<()> {
        let ast = self.ast;
        let text = ast.lexeme(name);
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
                    matches!(ast.node(target), Node::ThisExpression(_)) && !is_written(ast, parent)
                }
                None => {
                    !is_written(ast, node)
                        && matches!(self.resolve_reference(node),
                            Some(Declaration::Member(found, _) | Declaration::TopLevel(found, _))
                                if found == getter)
                }
            };
            if is_recursive {
                found.push((node, qualifier.is_some()));
            }
        });
        if found.is_empty() {
            return Ok(());
        }
        let is_generic = ty.is_some_and(|ty| self.depends_on_owner(ty));
        let owner = self.owner(getter);
        let is_in_extension =
            owner.is_some_and(|owner| matches!(ast.node(owner), Node::ExtensionDeclaration(_)));
        let may_inherit_type = ty.is_none()
            && owner.is_some_and(|owner| self.is_generic(owner))
            && self.overrides(getter, text)? != Some(false);
        for (node, has_this) in found {
            if is_generic && (has_this || !is_in_extension) {
                continue;
            }
            if may_inherit_type {
                self.mark_uncertain(RECURSIVE_GETTERS, node);
                continue;
            }
            let is_of_extended_type = if has_this {
                self.is_member_of_extended_type(getter, text)?
            } else {
                Some(false)
            };
            match is_of_extended_type {
                Some(true) => {}
                Some(false) => self.report_node(
                    RECURSIVE_GETTERS,
                    node,
                    format!("The getter '{text}' recursively returns itself."),
                ),
                None => self.mark_uncertain(RECURSIVE_GETTERS, node),
            }
        }
        Ok(())
    }

    fn initializing_formals(&mut self, node: NodeId) {
        if !self.is_enabled(FORMALS) {
            return;
        }
        let ast = self.ast;
        let (initializers, constructor_body, list) = match ast.node(node) {
            Node::ConstructorDeclaration(constructor) if constructor.factory_keyword.is_none() => (
                constructor.initializers,
                constructor.body,
                constructor.parameters,
            ),
            Node::PrimaryConstructorBody(primary) => {
                let Some(list) = scope::primary_constructor(ast, node) else {
                    return;
                };
                (primary.initializers, primary.body, list)
            }
            _ => return,
        };
        let Some(owner) = self.owner(node) else {
            return;
        };
        if matches!(ast.node(owner), Node::ExtensionTypeDeclaration(_)) {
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
        let parameters = self.parameters(Some(list));
        let parameters: HashMap<&str, &Parameter> = parameters
            .iter()
            .rev()
            .map(|parameter| (ast.lexeme(parameter.name), parameter))
            .collect();
        for (assignment, field, value) in candidates {
            if !matches!(ast.node(value), Node::SimpleIdentifier(_)) {
                continue;
            }
            let (field, value) = (ast.text(field), ast.text(value));
            let Some(&parameter) = parameters.get(value) else {
                continue;
            };
            let has_same_name = if is_private(field) {
                self.language_version >= PRIVATE_NAMED_PARAMETERS
                    && parameter.is_named
                    && field.strip_prefix('_') == Some(value)
            } else {
                field == value
            };
            let Some(field) = self
                .field_named(owner, field)
                .filter(|field| !field.is_static)
            else {
                continue;
            };
            if !has_same_name || self.bindings().uses(parameter.name).len() != 1 {
                continue;
            }
            let fits = self.fits(parameter, &field);
            if fits.is_none() {
                self.mark_uncertain(FORMALS, assignment);
            }
            if fits == Some(true) {
                self.report_node(
                    FORMALS,
                    assignment,
                    "Use an initializing formal to assign a parameter to a field.",
                );
            }
        }
    }

    fn fits(&self, parameter: &Parameter, field: &Field) -> Option<bool> {
        let declared = match self.field_type(field) {
            Formal::Known(ty) => Some(ty),
            Formal::Public | Formal::Elsewhere | Formal::Unknown => None,
        };
        let ty = parameter.ty.map(Type::Written);
        let is_dynamic = if parameter.is_function {
            Some(false)
        } else {
            self.is_dynamic(ty)
        };
        let is_converted = if parameter.is_function {
            parameter.is_generic
        } else {
            ty.is_none_or(|ty| self.can_be_converted(ty))
        };
        if is_dynamic == Some(true) {
            return self.takes_everything(declared?);
        }
        let is_assigned = is_dynamic == Some(false) && !is_converted;
        if is_assigned || self.can_be_a_function(declared?) == Some(false) && is_dynamic.is_some() {
            return Some(true);
        }
        let ty = ty.filter(|_| !parameter.is_function)?;
        self.is_same_or_nullable(declared?, ty).then_some(true)
    }
}
