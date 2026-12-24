use std::collections::{HashMap, HashSet};

use super::Linter;
use super::comments;
use super::creations::{Creation, is_type_like};
use super::inheritance::Supertype;
use super::libraries::{Answer, CORE_TYPES, LOWER, letter};
use super::references::is_private;
use super::scope::{self, Declaration};
use crate::Result;
use crate::ast::{Node, NodeId, NodeList, TypeParameterList};
use crate::options::Version;
use crate::token::{TokenId, TokenKind};

const PRIMARY_CONSTRUCTORS: Version = Version::new(3, 13);
const ENHANCED_ENUMS: Version = Version::new(2, 17);
const ENUMS: &str = "use_enums";
const FIRST: &str = "sort_constructors_first";
const REQUIRED_FIRST: &str = "always_put_required_named_parameters_first";
const TYPE_NAMES: &str = "avoid_types_as_parameter_names";
const UNNAMED_FIRST: &str = "sort_unnamed_constructors_first";

impl Linter<'_> {
    pub(super) fn constructors(&mut self, node: NodeId) -> Result<()> {
        let ast = self.ast;
        match ast.node(node) {
            Node::CompilationUnit(unit) if self.is_enabled(ENUMS) => {
                self.enum_like_classes(unit.declarations);
            }
            Node::BlockClassBody(body) => {
                let owner = ast.parent(node).map(|owner| ast.node(owner));
                if matches!(
                    owner,
                    Some(Node::ClassDeclaration(_) | Node::ExtensionTypeDeclaration(_))
                ) {
                    self.order_of_constructors(body.members);
                }
                let kind = match owner {
                    Some(Node::ClassDeclaration(_)) => "class",
                    Some(Node::MixinDeclaration(_)) => "mixin",
                    Some(Node::ExtensionDeclaration(_)) => "extension",
                    _ => "extension type",
                };
                if self.language_version >= PRIMARY_CONSTRUCTORS
                    && ast.next(body.left_bracket) == body.right_bracket
                    && !ast.has_comments_before(body.right_bracket)
                {
                    self.report_node(
                        "empty_container_bodies",
                        node,
                        format!(
                            "Empty {kind} bodies should be written using a ';' rather than '{{}}'."
                        ),
                    );
                }
            }
            Node::BlockEnumBody(body) => self.order_of_constructors(body.members),
            Node::ConstructorDeclaration(constructor)
                if self.language_version >= PRIMARY_CONSTRUCTORS =>
            {
                if let Some(name) = constructor.type_name {
                    self.report_node(
                        "unnecessary_type_name_in_constructor",
                        name,
                        "Unnecessary type name in a constructor.",
                    );
                }
                let in_enum = ast
                    .parent(node)
                    .is_some_and(|parent| matches!(ast.node(parent), Node::BlockEnumBody(_)));
                self.enum_const(constructor.const_keyword.filter(|_| in_enum));
            }
            Node::PrimaryConstructorDeclaration(primary)
                if self.language_version >= PRIMARY_CONSTRUCTORS =>
            {
                let in_enum = ast
                    .parent(node)
                    .is_some_and(|parent| matches!(ast.node(parent), Node::EnumDeclaration(_)));
                self.enum_const(primary.const_keyword.filter(|_| in_enum));
            }
            Node::PrimaryConstructorBody(primary) => {
                let is_empty = match ast.node(primary.body) {
                    Node::EmptyFunctionBody(_) => true,
                    Node::BlockFunctionBody(body) => {
                        matches!(ast.node(body.block), Node::Block(block) if block.statements.is_empty())
                    }
                    _ => false,
                };
                if is_empty
                    && primary.metadata.is_empty()
                    && primary.initializers.is_empty()
                    && comments::find(ast, ast.begin(node)).is_none()
                {
                    self.report_token(
                        "unnecessary_primary_constructor_body",
                        primary.this_keyword,
                        "Unnecessary primary constructor body.",
                    );
                }
            }
            Node::FormalParameterList(list) => {
                if self.language_version < PRIMARY_CONSTRUCTORS {
                    self.final_parameters(node, list.parameters);
                }
                if self.is_enabled(REQUIRED_FIRST) {
                    self.required_parameters(node, list.parameters);
                }
                if self.is_enabled(TYPE_NAMES) {
                    self.parameters_named_like_types(node, list.parameters)?;
                }
            }
            Node::CatchClause(clause) if self.is_enabled(TYPE_NAMES) => {
                if let Some(parameter) = clause.exception_parameter
                    && let Node::CatchClauseParameter(caught) = ast.node(parameter)
                {
                    self.type_as_name(node, caught.name)?;
                }
            }
            Node::TypeParameterList(list) if self.is_enabled(TYPE_NAMES) => {
                self.type_parameters_named_like_types(node, list)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn enum_const(&mut self, keyword: Option<TokenId>) {
        if let Some(keyword) = keyword {
            self.report_token(
                "unnecessary_const_in_enum_constructor",
                keyword,
                "Unnecessary 'const' keyword in an enum constructor.",
            );
        }
    }

    fn order_of_constructors(&mut self, members: NodeList) {
        if !self.is_enabled(FIRST) && !self.is_enabled(UNNAMED_FIRST) {
            return;
        }
        const MESSAGE: &str =
            "Constructor declarations should be before non-constructor declarations.";
        let ast = self.ast;
        let mut after_others = false;
        let mut after_named = false;
        for &member in ast.list(members) {
            match ast.node(member) {
                Node::ConstructorDeclaration(constructor) => {
                    let (start, end) = self.constructor_name_range(member);
                    if after_others {
                        self.report(FIRST, start, end, MESSAGE);
                    }
                    let is_unnamed = constructor
                        .name
                        .is_none_or(|name| ast.lexeme(name) == "new");
                    if is_unnamed && after_named {
                        self.report(
                            UNNAMED_FIRST,
                            start,
                            end,
                            "Invalid location for the unnamed constructor.",
                        );
                    }
                    after_named |= !is_unnamed;
                }
                Node::PrimaryConstructorBody(primary) if after_others => {
                    self.report_token(FIRST, primary.this_keyword, MESSAGE);
                }
                Node::PrimaryConstructorBody(_) => {}
                _ => after_others = true,
            }
        }
    }

    fn final_parameters(&mut self, node: NodeId, parameters: NodeList) {
        let ast = self.ast;
        let is_type = ast
            .parent(node)
            .is_some_and(|parent| matches!(ast.node(parent), Node::GenericFunctionType(_)));
        if is_type {
            return;
        }
        for &parameter in ast.list(parameters) {
            if let Node::RegularFormalParameter(formal) = ast.node(parameter)
                && formal.function_typed_suffix.is_none()
                && let Some(keyword) = formal
                    .const_final_or_var_keyword
                    .filter(|&keyword| ast.kind(keyword) == TokenKind::KwFinal)
            {
                self.report_token(
                    "avoid_final_parameters",
                    keyword,
                    "Parameters should not be marked as 'final'.",
                );
            }
        }
    }

    fn are_super_parameters_in_order(&self, list: NodeId, named: &[NodeId]) -> Option<bool> {
        let ast = self.ast;
        let is_super = |&&node: &&NodeId| matches!(ast.node(node), Node::SuperFormalParameter(_));
        let supers: Vec<NodeId> = named.iter().filter(is_super).copied().collect();
        if supers.len() <= 1 {
            return Some(true);
        }
        let constructor = ast.parent(list)?;
        if self.has_generic_superclass(constructor) {
            return Some(false);
        }
        let mut last = 0;
        for node in supers {
            let name = self.parameter_name(node)?;
            let target = self.super_parameter(constructor, list, node, name)?;
            let place = ast.offset(target);
            if place < last {
                return Some(false);
            }
            last = place;
        }
        Some(true)
    }

    fn has_generic_superclass(&self, constructor: NodeId) -> bool {
        let ast = self.ast;
        let superclass = self.superclass(constructor).map(|ty| ast.node(ty));
        let Some(Node::NamedType(superclass)) = superclass else {
            return false;
        };
        superclass.type_arguments.is_some()
            || self
                .top_level(ast.lexeme(superclass.name))
                .is_some_and(|class| self.is_generic(class))
    }

    fn required_parameters(&mut self, node: NodeId, parameters: NodeList) {
        let ast = self.ast;
        let named: Vec<NodeId> = ast
            .list(parameters)
            .iter()
            .copied()
            .filter(|&parameter| self.is_named_parameter(parameter))
            .collect();
        let is_required = |parameter: NodeId| {
            let keyword = match ast.node(parameter) {
                Node::RegularFormalParameter(formal) => formal.required_keyword,
                Node::FieldFormalParameter(formal) => formal.required_keyword,
                Node::SuperFormalParameter(formal) => formal.required_keyword,
                _ => None,
            };
            keyword.is_some() || self.has_annotation(parameter, "required")
        };
        let after = |skips_super: bool| {
            let mut has_optional = false;
            let mut found = Vec::new();
            for &parameter in &named {
                if is_required(parameter) {
                    if has_optional {
                        found.push(parameter);
                    }
                } else if !skips_super
                    || !matches!(ast.node(parameter), Node::SuperFormalParameter(_))
                {
                    has_optional = true;
                }
            }
            found
        };
        let (skipping, counting) = (after(true), after(false));
        let found = if skipping == counting {
            skipping
        } else {
            match self.are_super_parameters_in_order(node, &named) {
                Some(true) => skipping,
                Some(false) => counting,
                None => {
                    let skipping_set: HashSet<NodeId> = skipping.iter().copied().collect();
                    for parameter in counting {
                        if let Some(name) = self.parameter_name(parameter)
                            && !skipping_set.contains(&parameter)
                        {
                            self.mark_uncertain_token(REQUIRED_FIRST, name);
                        }
                    }
                    skipping
                }
            }
        };
        for parameter in found {
            if let Some(name) = self.parameter_name(parameter) {
                self.report_token(
                    REQUIRED_FIRST,
                    name,
                    "Required named parameters should be before optional named parameters.",
                );
            }
        }
    }

    fn is_type_name(&mut self, node: NodeId, name: &str) -> Result<Option<bool>> {
        let ast = self.ast;
        let core = CORE_TYPES.get_key_value(name).map(|(name, _)| *name);
        Ok(match self.resolve(node, name) {
            Some(Declaration::TypeParameter(_)) => Some(true),
            Some(Declaration::TopLevel(declaration, _)) => Some(matches!(
                ast.node(declaration),
                Node::ClassDeclaration(_)
                    | Node::ClassTypeAlias(_)
                    | Node::ExtensionTypeDeclaration(_)
                    | Node::FunctionTypeAlias(_)
                    | Node::GenericTypeAlias(_)
            )),
            Some(_) => Some(false),
            None => match core.filter(|name| *name != "FutureOr") {
                Some(name) => (self.imports(name)? != Answer::Yes).then_some(true),
                None if is_type_like(name) => {
                    let answer = match letter(name) {
                        Some(name) => self.imports(name)?,
                        None => Answer::Unknown,
                    };
                    (answer == Answer::No).then_some(false)
                }
                None => {
                    let is_class = !self.is_in_closure(node) && self.imports(LOWER)? == Answer::Yes;
                    (!is_class).then_some(false)
                }
            },
        })
    }

    fn is_in_closure(&self, node: NodeId) -> bool {
        let ast = self.ast;
        let owner = match ast.node(node) {
            Node::FormalParameterList(_) => ast.parent(node),
            _ => return true,
        };
        owner.is_none_or(|owner| {
            matches!(ast.node(owner), Node::FunctionExpression(_))
                && !ast
                    .parent(owner)
                    .is_some_and(|owner| matches!(ast.node(owner), Node::FunctionDeclaration(_)))
        })
    }

    fn type_as_name(&mut self, node: NodeId, name: TokenId) -> Result<()> {
        let text = self.ast.lexeme(name);
        match self.is_type_name(node, text)? {
            Some(true) => self.report_token(
                TYPE_NAMES,
                name,
                format!("The parameter name '{text}' matches a visible type name."),
            ),
            Some(false) => {}
            None => self.mark_uncertain_token(TYPE_NAMES, name),
        }
        Ok(())
    }

    fn parameters_named_like_types(&mut self, node: NodeId, parameters: NodeList) -> Result<()> {
        let ast = self.ast;
        for &parameter in ast.list(parameters) {
            let (ty, suffix, name) = match ast.node(parameter) {
                Node::RegularFormalParameter(formal) if !self.is_declaring(parameter) => {
                    (formal.ty, formal.function_typed_suffix, formal.name)
                }
                Node::SuperFormalParameter(formal) => {
                    (formal.ty, formal.function_typed_suffix, Some(formal.name))
                }
                _ => continue,
            };
            if let Some(name) = name
                && ty.is_none()
                && suffix.is_none()
            {
                self.type_as_name(node, name)?;
            }
        }
        Ok(())
    }

    fn type_parameters_named_like_types(
        &mut self,
        node: NodeId,
        list: &TypeParameterList,
    ) -> Result<()> {
        let ast = self.ast;
        let owner = self
            .ancestors(node)
            .find(|&ancestor| match ast.node(ancestor) {
                Node::ClassDeclaration(_)
                | Node::FunctionDeclaration(_)
                | Node::GenericFunctionType(_)
                | Node::MethodDeclaration(_) => true,
                Node::FunctionExpression(_) => !ast
                    .parent(ancestor)
                    .is_some_and(|parent| matches!(ast.node(parent), Node::FunctionDeclaration(_))),
                _ => false,
            });
        let Some(owner) = owner else {
            return Ok(());
        };
        let is_method = matches!(ast.node(owner), Node::MethodDeclaration(_));
        for &parameter in ast.list(list.type_parameters) {
            let Node::TypeParameter(parameter) = ast.node(parameter) else {
                continue;
            };
            let name = ast.lexeme(parameter.name);
            let found = match self.resolve(owner, name) {
                Some(Declaration::TypeParameter(_)) if is_method => Some(false),
                _ => self.is_type_name(owner, name)?,
            };
            match found {
                Some(true) => self.report_token(
                    TYPE_NAMES,
                    parameter.name,
                    format!("The type parameter name '{name}' matches a visible type name."),
                ),
                Some(false) => {}
                None => self.mark_uncertain_token(TYPE_NAMES, parameter.name),
            }
        }
        Ok(())
    }

    fn constants_of(&self, class: NodeId) -> Vec<NodeId> {
        let ast = self.ast;
        let mut constants = Vec::new();
        for &member in ast.list(self.members_of(class)) {
            let Node::FieldDeclaration(field) = ast.node(member) else {
                continue;
            };
            let Node::VariableDeclarationList(list) = ast.node(field.fields) else {
                continue;
            };
            let is_const = list
                .keyword
                .is_some_and(|keyword| ast.kind(keyword) == TokenKind::KwConst);
            if field.static_keyword.is_none() || !is_const {
                continue;
            }
            for &variable in ast.list(list.variables) {
                if let Node::VariableDeclaration(variable) = ast.node(variable)
                    && let Some(value) = variable.initializer
                    && self.creation(value) == Creation::Of(class)
                    && !self.creates_with_factory(class, value)
                {
                    constants.push(value);
                }
            }
        }
        constants
    }

    fn creates_with_factory(&self, class: NodeId, value: NodeId) -> bool {
        let ast = self.ast;
        let name = self.created(value).and_then(|created| created.constructor);
        self.members_named(class, name.unwrap_or("new"))
            .iter()
            .any(|&member| {
                matches!(ast.node(member), Node::ConstructorDeclaration(constructor)
                    if constructor.factory_keyword.is_some())
            })
    }

    fn may_be_enum(&self, node: NodeId) -> bool {
        const OF_ENUMS: [&str; 4] = ["hashCode", "index", "==", "values"];
        let ast = self.ast;
        let Node::ClassDeclaration(class) = ast.node(node) else {
            return false;
        };
        let is_plain = match class.extends_clause.map(|clause| ast.node(clause)) {
            Some(Node::ExtendsClause(clause)) => ast.text(clause.superclass) == "Object",
            _ => true,
        };
        if class.augment_keyword.is_some() || class.abstract_keyword.is_some() || !is_plain {
            return false;
        }
        let is_public =
            scope::name_of(ast, class.name_part).is_some_and(|name| !is_private(ast.lexeme(name)));
        let is_open = |name: Option<&str>| is_public && !name.is_some_and(is_private);
        if let Node::PrimaryConstructorDeclaration(primary) = ast.node(class.name_part) {
            let name = match primary.constructor_name.map(|name| ast.node(name)) {
                Some(Node::PrimaryConstructorName(name)) => Some(ast.lexeme(name.name)),
                _ => None,
            };
            let Node::FormalParameterList(list) = ast.node(primary.formal_parameters) else {
                return false;
            };
            let has_member = ast.list(list.parameters).iter().any(|&parameter| {
                self.parameter_name(parameter)
                    .is_some_and(|name| OF_ENUMS.contains(&ast.lexeme(name)))
            });
            if primary.const_keyword.is_none() || is_open(name) || has_member {
                return false;
            }
        }
        ast.list(self.members_of(node))
            .iter()
            .all(|&member| match ast.node(member) {
                Node::MethodDeclaration(method) => !OF_ENUMS.contains(&ast.lexeme(method.name)),
                Node::FieldDeclaration(field) => self
                    .variable_names(field.fields)
                    .into_iter()
                    .all(|name| !OF_ENUMS.contains(&ast.lexeme(name))),
                Node::ConstructorDeclaration(constructor) => {
                    let name = constructor.name.map(|name| ast.lexeme(name));
                    (constructor.factory_keyword.is_some() || constructor.const_keyword.is_some())
                        && !is_open(name)
                }
                _ => true,
            })
    }

    fn enum_like_classes(&mut self, declarations: NodeList) {
        let ast = self.ast;
        if self.language_version < ENHANCED_ENUMS {
            return;
        }
        let mut classes = HashMap::new();
        for &class in ast.list(declarations) {
            if self.may_be_enum(class) {
                let constants: HashSet<NodeId> = self.constants_of(class).into_iter().collect();
                if constants.len() >= 2 {
                    _ = classes.insert(class, constants);
                }
            }
        }
        if classes.is_empty() {
            return;
        }
        for &declaration in ast.list(declarations) {
            for ty in self.supertypes(declaration) {
                if let Node::NamedType(named) = ast.node(ty)
                    && matches!(ast.node(declaration), Node::ClassDeclaration(_))
                    && let Some(superclass) = self.top_level(ast.lexeme(named.name))
                    && let Supertype::Class(superclass) = self.followed(superclass)
                {
                    _ = classes.remove(&superclass);
                }
            }
        }
        let mut is_known = !self.has_parts();
        scope::walk(ast, ast.root, &mut |node| {
            let is_call = matches!(
                ast.node(node),
                Node::MethodInvocation(_) | Node::InstanceCreationExpression(_)
            );
            if !is_call || classes.is_empty() {
                return;
            }
            match self.creation(node) {
                Creation::Of(class) => {
                    let is_other = classes
                        .get(&class)
                        .is_some_and(|constants| !constants.contains(&node));
                    if is_other && !self.creates_with_factory(class, node) {
                        _ = classes.remove(&class);
                    }
                }
                Creation::Unknown | Creation::Elsewhere => {
                    let created = self.created(node);
                    let constructor = created.and_then(|created| created.constructor);
                    is_known &= !constructor.is_some_and(is_private);
                }
                Creation::No => {}
            }
        });
        for class in classes.into_keys() {
            match self.type_name_of(class) {
                Some(name) if is_known => {
                    self.report_token(ENUMS, name, "Class should be an enum.");
                }
                Some(name) => self.mark_uncertain_token(ENUMS, name),
                None => {}
            }
        }
    }

    pub(super) fn constructor_name_range(&self, node: NodeId) -> (u32, u32) {
        let ast = self.ast;
        let range = |first: TokenId, last: TokenId| (ast.token(first).offset, ast.token(last).end);
        match ast.node(node) {
            Node::ConstructorDeclaration(constructor) => {
                let first = constructor
                    .type_name
                    .map(|name| ast.begin(name))
                    .or(constructor.new_keyword)
                    .or(constructor.factory_keyword);
                let last = constructor
                    .name
                    .or(constructor.type_name.map(|name| ast.end(name)))
                    .or(first);
                match (first, last) {
                    (Some(first), Some(last)) => range(first, last),
                    _ => (ast.offset(node), ast.end_offset(node)),
                }
            }
            Node::PrimaryConstructorDeclaration(primary) => range(
                primary.const_keyword.unwrap_or(primary.type_name),
                primary
                    .constructor_name
                    .map_or(primary.type_name, |name| ast.end(name)),
            ),
            _ => (ast.offset(node), ast.end_offset(node)),
        }
    }
}
