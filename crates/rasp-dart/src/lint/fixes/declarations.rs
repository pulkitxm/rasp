use super::{Edits, Owners};
use crate::ast::{Node, NodeId, NodeList};
use crate::lint::comments;
use crate::lint::fix::Edit;
use crate::lint::references::WILDCARDS;
use crate::lint::scope::{self};
use crate::lint::types::{Formal, Type};
use crate::lint::{Finding, Linter};
use crate::token::TokenKind;

impl Linter<'_> {
    pub(super) fn null_initializer_edits(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let node = owners.exact(ast, finding, |node| {
            matches!(
                node,
                Node::VariableDeclaration(_)
                    | Node::RegularFormalParameter(_)
                    | Node::FieldFormalParameter(_)
                    | Node::SuperFormalParameter(_)
            )
        })?;
        let Node::VariableDeclaration(variable) = ast.node(node) else {
            let name = self.parameter_name(node)?;
            return Some(vec![Edit::delete(self.stop(name), finding.end)]);
        };
        let mut edits = vec![Edit::delete(self.stop(variable.name), finding.end)];
        if let Node::VariableDeclarationList(list) = ast.node(ast.parent(node)?)
            && let Some(late) = list.late_keyword
        {
            if list.variables.len() > 1 {
                return None;
            }
            edits.push(Edit::delete(
                self.token_start(late),
                self.token_start(ast.next(late)),
            ));
        }
        Some(edits)
    }

    fn are_typed(&self, parameters: NodeId) -> bool {
        let Node::FormalParameterList(list) = self.ast.node(parameters) else {
            return false;
        };
        let parameters = self.ast.list(list.parameters).iter();
        parameters.copied().all(|parameter| {
            matches!(self.ast.node(parameter), Node::RegularFormalParameter(parameter)
                if parameter.ty.is_some()
                    && parameter.function_typed_suffix.is_none()
                    && parameter.default_clause.is_none()
                    && parameter.const_final_or_var_keyword.is_none()
                    && parameter.covariant_keyword.is_none())
        })
    }

    pub(super) fn function_alias(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (name, node) = owners.owner(finding)?;
        let Node::FunctionTypeAlias(alias) = ast.node(node) else {
            return None;
        };
        if !self.are_typed(alias.parameters) {
            return None;
        }
        let named_until = alias
            .type_parameters
            .map_or(self.stop(name), |list| ast.end_offset(list));
        let named = &ast.source[finding.start as usize..named_until as usize];
        let returned = alias.return_type.map(|ty| format!("{} ", ast.text(ty)));
        let new = format!(
            "{named} = {}Function{}",
            returned.unwrap_or_default(),
            ast.text(alias.parameters)
        );
        let start = self.token_start(ast.next(alias.typedef_keyword));
        Some(vec![Edit::replace(
            start,
            self.token_start(alias.semicolon),
            new,
        )])
    }

    pub(super) fn function_type_fix(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let node = owners.exact(ast, finding, |node| {
            matches!(
                node,
                Node::RegularFormalParameter(_)
                    | Node::FieldFormalParameter(_)
                    | Node::SuperFormalParameter(_)
            )
        })?;
        let mut suffix = None;
        ast.for_each_child(node, &mut |child| {
            if let Node::FunctionTypedFormalParameterSuffix(found) = ast.node(child) {
                suffix = Some((child, found));
            }
        });
        let (end, suffix) = suffix?;
        let name = self.parameter_name(node)?;
        let period = ast.previous(name);
        let named = if ast.kind(period) == TokenKind::Period {
            ast.previous(period)
        } else {
            name
        };
        let mut word = ast.begin(node);
        while matches!(
            ast.kind(word),
            TokenKind::KwRequired | TokenKind::KwCovariant
        ) {
            word = ast.next(word);
        }
        let is_variable = matches!(
            ast.kind(word),
            TokenKind::KwConst | TokenKind::KwFinal | TokenKind::KwVar
        );
        let is_plain = !is_variable
            && ast.end_offset(node) == ast.end_offset(end)
            && ast.list(ast.metadata(node)).is_empty()
            && self.are_typed(suffix.formal_parameters);
        let start = self.token_start(named);
        let before = ast.source[finding.start as usize..start as usize].trim_end();
        let gap = if before.is_empty() { "" } else { " " };
        let new = format!(
            "{before}{gap}Function{}{}{} {}",
            suffix.type_parameters.map_or("", |list| ast.text(list)),
            ast.text(suffix.formal_parameters),
            suffix.question.map_or("", |_| "?"),
            &ast.source[start as usize..self.stop(name) as usize],
        );
        is_plain.then(|| vec![Edit::replace(finding.start, finding.end, new)])
    }

    fn in_list(&self, list: NodeList, item: NodeId) -> Option<Edit> {
        let ast = self.ast;
        let list = ast.list(list);
        let index = list.iter().position(|&found| found == item)?;
        let before = ast.previous(ast.begin(item));
        let start = match ast.kind(before) {
            TokenKind::Colon | TokenKind::Comma => self.token_start(before),
            _ => ast.offset(item),
        };
        if self.leaves_a_comment(start, ast.end_offset(item))
            || self.leaves_a_comment(ast.offset(item), ast.end_offset(item))
        {
            return None;
        }
        Some(match index.checked_sub(1) {
            Some(before) => Edit::delete(ast.end_offset(list[before]), ast.end_offset(item)),
            None => Edit::delete(ast.offset(item), ast.offset(*list.get(1)?)),
        })
    }

    fn is_plain_assignment(&self, statement: NodeId) -> bool {
        let ast = self.ast;
        let Node::ExpressionStatement(statement) = ast.node(statement) else {
            return false;
        };
        matches!(ast.node(statement.expression), Node::AssignmentExpression(assignment)
        if ast.kind(assignment.operator) == TokenKind::Eq
            && matches!(ast.node(assignment.right_hand_side), Node::SimpleIdentifier(_))
            && matches!(ast.node(assignment.left_hand_side), Node::PropertyAccess(access)
                if access.target.is_some_and(|target| {
                    matches!(ast.node(target), Node::ThisExpression(_))
                })))
    }

    fn assigned_field(&self, node: NodeId) -> Option<&str> {
        let ast = self.ast;
        match ast.node(node) {
            Node::ConstructorFieldInitializer(node) => Some(ast.text(node.field_name)),
            Node::ExpressionStatement(node) => self.assigned_field(node.expression),
            Node::AssignmentExpression(node) => match ast.node(node.left_hand_side) {
                Node::PropertyAccess(access) => Some(ast.text(access.property_name)),
                _ => None,
            },
            _ => None,
        }
    }

    fn is_built_alone(&self, owners: &Owners<'_>, constructor: NodeId) -> bool {
        let ast = self.ast;
        let Some(owner) = self.ancestor(constructor, |node| {
            matches!(node, Node::ClassDeclaration(_) | Node::EnumDeclaration(_))
        }) else {
            return false;
        };
        let Node::ClassDeclaration(class) = ast.node(owner) else {
            return true;
        };
        let Some(name) = scope::name_of(ast, class.name_part).map(|name| ast.lexeme(name)) else {
            return false;
        };
        let is_closed = class.final_keyword.is_some() || name.starts_with('_');
        class.extends_clause.is_none()
            && class.with_clause.is_none()
            && is_closed
            && !self.has_parts()
            && !owners.is_extended(ast, name)
    }

    pub(super) fn initializing_formal(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let node = owners.exact(ast, finding, |node| {
            matches!(
                node,
                Node::ConstructorFieldInitializer(_) | Node::AssignmentExpression(_)
            )
        })?;
        let constructor = self.ancestor(node, |node| {
            matches!(
                node,
                Node::ConstructorDeclaration(_) | Node::PrimaryConstructorBody(_)
            )
        })?;
        let (list, initializers, body, header) = match ast.node(constructor) {
            Node::ConstructorDeclaration(node) => (
                node.parameters,
                node.initializers,
                node.body,
                ast.end_offset(node.parameters),
            ),
            Node::PrimaryConstructorBody(node) => (
                scope::primary_constructor(ast, constructor)?,
                node.initializers,
                node.body,
                self.stop(node.this_keyword),
            ),
            _ => return None,
        };
        let field = self.assigned_field(node)?;
        let members = match ast.node(ast.parent(constructor)?) {
            Node::BlockClassBody(body) => body.members,
            Node::BlockEnumBody(body) => body.members,
            _ => return None,
        };
        let fields = owners.fields(self, members);
        let declared = fields.get(field)?;
        let removed = if let Node::ConstructorFieldInitializer(_) = ast.node(node) {
            if initializers.len() == 1 {
                Edit::delete(header, finding.end)
            } else {
                self.in_list(initializers, node)?
            }
        } else {
            let statement = ast.parent(node)?;
            let Node::Block(block) = ast.node(ast.parent(statement)?) else {
                return None;
            };
            let statements = ast.list(block.statements);
            let index = statements.iter().position(|&found| found == statement)?;
            let is_first = statements[..=index]
                .iter()
                .all(|&found| self.is_plain_assignment(found));
            let others = ast.list(initializers).iter().chain(statements);
            let is_only = others
                .filter(|&&other| self.assigned_field(other) == Some(field))
                .count()
                == 1;
            if !is_first || !is_only || !self.is_built_alone(owners, constructor) {
                return None;
            }
            if statements.len() == 1 {
                let before = ast.list(initializers).last();
                let start = before.map_or(header, |&before| ast.end_offset(before));
                Edit::replace(start, ast.end_offset(body), ";")
            } else {
                self.in_list(block.statements, statement)?
            }
        };
        let value = ast.lexeme(ast.previous(ast.next(ast.end(node))));
        let Node::FormalParameterList(list) = ast.node(list) else {
            return None;
        };
        let parameter = *ast.list(list.parameters).iter().find(|&&parameter| {
            self.parameter_name(parameter)
                .is_some_and(|name| ast.lexeme(name) == value)
        })?;
        let Node::RegularFormalParameter(formal) = ast.node(parameter) else {
            return None;
        };
        let name = formal.name?;
        let is_documented = comments::of(ast, constructor)
            .is_some_and(|doc| !comments::references_to(&ast.source, &doc, value).is_empty());
        if formal.function_typed_suffix.is_some() || (is_documented && field != value) {
            return None;
        }
        let new = format!("this.{field}");
        let mut edits = vec![
            removed,
            Edit::replace(self.token_start(name), self.stop(name), new),
        ];
        if let Some(ty) = formal.ty {
            let Formal::Known(declared) = self.field_type(declared) else {
                return None;
            };
            if self.same_type(declared, Type::Written(ty))? {
                let next = self.token_start(ast.next(ast.end(ty)));
                edits.push(Edit::delete(ast.offset(ty), next));
            }
        }
        Some(edits)
    }

    pub(super) fn empty_body(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let (bracket, _) = owners.owner(finding)?;
        let before = self.stop(self.ast.previous(bracket));
        let between = &self.ast.source[before as usize..finding.start as usize];
        let start = if between.trim().is_empty() {
            before
        } else {
            finding.start
        };
        Some(vec![Edit::replace(start, finding.end, ";")])
    }

    pub(super) fn without_new_name(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (name, _) = owners.owner(finding)?;
        let period = ast.previous(name);
        let next = self.token_start(ast.next(name));
        (ast.kind(period) == TokenKind::Period)
            .then(|| vec![Edit::delete(self.token_start(period), next)])
    }

    pub(super) fn wildcard(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (name, node) = owners.owner(finding)?;
        let root = match ast.node(node) {
            Node::RegularFormalParameter(parameter) if !parameter.kind.is_named() => {
                let function = ast.parent(ast.parent(node)?)?;
                match ast.node(function) {
                    Node::FunctionExpression(_) => function,
                    Node::MethodDeclaration(method)
                        if method
                            .modifier_keyword
                            .is_some_and(|word| ast.kind(word) == TokenKind::KwStatic) =>
                    {
                        function
                    }
                    _ => return None,
                }
            }
            Node::VariableDeclaration(_) => {
                let list = ast.parent(node).map(|list| ast.node(list));
                let is_late = matches!(list, Some(Node::VariableDeclarationList(list))
                    if list.late_keyword.is_some());
                self.ancestor(node, |node| matches!(node, Node::Block(_)))
                    .filter(|_| !is_late)?
            }
            _ => return None,
        };
        let text = ast.lexeme(name);
        let mut is_unused = self.language_version >= WILDCARDS && !self.is_used(root, name);
        scope::walk(ast, root, &mut |node| {
            is_unused &= !matches!(ast.node(node), Node::AssignedVariablePattern(pattern)
                if ast.lexeme(pattern.name) == text);
        });
        is_unused.then(|| vec![Edit::replace(finding.start, finding.end, "_")])
    }
}
