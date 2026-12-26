use super::Linter;
use super::creations::is_type_like;
use super::libraries::OBJECT_MEMBERS;
use super::scope::{self, Declaration};
use crate::ast::{ConstructorDeclaration, Node, NodeId};

const ASSERTS: &str = "prefer_asserts_in_initializer_lists";
pub(super) const CONST_FIELDS: &str = "avoid_field_initializers_in_const_classes";

impl Linter<'_> {
    fn constructors_of(&self, class: NodeId) -> (usize, bool) {
        if let Some(&known) = self.constructors.borrow().get(&class) {
            return known;
        }
        let found = self.count_constructors(class);
        _ = self.constructors.borrow_mut().insert(class, found);
        found
    }

    fn count_constructors(&self, class: NodeId) -> (usize, bool) {
        let ast = self.ast;
        let mut count = 0;
        let mut has_const = false;
        for &member in ast.list(self.members_of(class)) {
            if let Node::ConstructorDeclaration(constructor) = ast.node(member) {
                count += 1;
                has_const |= constructor.const_keyword.is_some();
            }
        }
        if let Some(Node::PrimaryConstructorDeclaration(primary)) =
            self.primary_of(class).map(|primary| ast.node(primary))
        {
            count += 1;
            has_const |= primary.const_keyword.is_some();
        }
        (count, has_const)
    }

    fn uses_parameters_of(&self, list: NodeId, value: NodeId) -> bool {
        let ast = self.ast;
        let bindings = self.bindings();
        let mut is_used = false;
        scope::walk(ast, value, &mut |node| {
            is_used |= bindings
                .target(node)
                .and_then(|target| bindings.declaration(target))
                .is_some_and(|parameter| ast.parent(parameter) == Some(list));
        });
        is_used
    }

    pub(super) fn constant_fields(&mut self, node: NodeId, fields: NodeId) {
        let ast = self.ast;
        let Some(class) = self.owner(node) else {
            return;
        };
        let Node::VariableDeclarationList(list) = ast.node(fields) else {
            return;
        };
        if !matches!(ast.node(class), Node::ClassDeclaration(_))
            || !self.is_final(list.keyword)
            || !self.constructors_of(class).1
        {
            return;
        }
        for &variable in ast.list(list.variables) {
            let Node::VariableDeclaration(declaration) = ast.node(variable) else {
                continue;
            };
            let Some(value) = declaration.initializer else {
                continue;
            };
            let is_used = matches!(self.primary_of(class).map(|primary| ast.node(primary)),
                Some(Node::PrimaryConstructorDeclaration(primary))
                    if self.uses_parameters_of(primary.formal_parameters, value));
            if !is_used {
                self.constant_field(variable);
            }
        }
    }

    fn constant_field(&mut self, node: NodeId) {
        self.report_node(
            CONST_FIELDS,
            node,
            "Fields in 'const' classes should not have initializers.",
        );
    }

    pub(super) fn constant_initializer(&mut self, node: NodeId, value: NodeId) {
        let ast = self.ast;
        let Some(constructor) = ast.parent(node) else {
            return;
        };
        let Some(class) = self.owner(constructor) else {
            return;
        };
        let (list, is_const) = match ast.node(constructor) {
            Node::ConstructorDeclaration(constructor) => {
                (constructor.parameters, constructor.const_keyword.is_some())
            }
            _ => match self.primary_of(class).map(|primary| ast.node(primary)) {
                Some(Node::PrimaryConstructorDeclaration(primary)) => {
                    (primary.formal_parameters, primary.const_keyword.is_some())
                }
                _ => return,
            },
        };
        if is_const
            && matches!(ast.node(class), Node::ClassDeclaration(_))
            && self.constructors_of(class).0 == 1
            && !self.uses_parameters_of(list, value)
        {
            self.constant_field(node);
        }
    }

    pub(super) fn constructor_asserts(&mut self, node: NodeId, body: NodeId) {
        if !self.is_enabled(ASSERTS) {
            return;
        }
        let ast = self.ast;
        let is_factory = matches!(ast.node(node), Node::ConstructorDeclaration(ConstructorDeclaration {
            factory_keyword, ..
        }) if factory_keyword.is_some());
        let Node::BlockFunctionBody(body) = ast.node(body) else {
            return;
        };
        let Node::Block(block) = ast.node(body.block) else {
            return;
        };
        if is_factory {
            return;
        }
        for &statement in ast.list(block.statements) {
            if !matches!(ast.node(statement), Node::AssertStatement(_)) {
                return;
            }
            match self.needs_instance(node, statement) {
                Some(true) => {}
                Some(false) => self.report_token(
                    ASSERTS,
                    ast.begin(statement),
                    "Assert should be in the initializer list.",
                ),
                None => self.mark_uncertain(ASSERTS, statement),
            }
        }
    }

    fn needs_instance(&self, constructor: NodeId, statement: NodeId) -> Option<bool> {
        let ast = self.ast;
        let class = self.owner(constructor)?;
        let is_class = matches!(ast.node(class), Node::ClassDeclaration(_));
        let is_generic = self.is_generic(class);
        let (list, has_supertypes) = match ast.node(constructor) {
            Node::ConstructorDeclaration(constructor) => {
                (Some(constructor.parameters), self.has_other_members(class))
            }
            _ => (
                scope::primary_constructor(ast, constructor),
                self.has_other_members(class),
            ),
        };
        let is_initialized = |name: &str| {
            list.and_then(|list| self.parameter_named(list, name))
                .is_some_and(|parameter| {
                    matches!(ast.node(parameter), Node::FieldFormalParameter(_))
                })
        };
        let mut answer = Some(false);
        scope::walk(ast, statement, &mut |node| {
            if answer == Some(true) {
                return;
            }
            let found = match ast.node(node) {
                Node::ThisExpression(_) | Node::SuperExpression(_) => Some(true),
                _ if !is_class => Some(false),
                Node::SimpleIdentifier(_) if self.bindings().target(node).is_some() => Some(false),
                Node::SimpleIdentifier(_) => {
                    let name = ast.text(node);
                    let is_instance = |member: NodeId| match ast.node(member) {
                        Node::FieldDeclaration(field) => {
                            field.static_keyword.is_none()
                                && !(is_initialized(name)
                                    && !(is_generic && self.has_generic_type(field.fields)))
                        }
                        Node::MethodDeclaration(method) => method.modifier_keyword.is_none(),
                        Node::RegularFormalParameter(parameter) => {
                            is_generic && parameter.ty.is_some_and(|ty| self.has_type_parameter(ty))
                        }
                        _ => false,
                    };
                    match self.resolve(node, name) {
                        Some(Declaration::Member(member, _)) => {
                            let is_member = is_instance(member);
                            if !is_member || scope::is_reference(ast, node) {
                                Some(is_member)
                            } else {
                                None
                            }
                        }
                        Some(_) => Some(false),
                        None if OBJECT_MEMBERS.contains(&name) => {
                            scope::is_reference(ast, node).then_some(true)
                        }
                        None if has_supertypes && !is_type_like(name) => None,
                        None => Some(false),
                    }
                }
                _ => Some(false),
            };
            match found {
                Some(true) => answer = found,
                Some(false) => {}
                None => answer = None,
            }
        });
        answer
    }

    fn has_generic_type(&self, fields: NodeId) -> bool {
        matches!(self.ast.node(fields), Node::VariableDeclarationList(list)
            if list.ty.is_some_and(|ty| self.has_type_parameter(ty)))
    }

    fn has_other_members(&self, class: NodeId) -> bool {
        matches!(self.ast.node(class), Node::ClassDeclaration(class)
            if class.extends_clause.is_some() || class.with_clause.is_some())
    }
}
