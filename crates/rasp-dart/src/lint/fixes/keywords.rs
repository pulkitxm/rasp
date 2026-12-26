use super::{Edits, Owners};
use crate::ast::{Node, NodeId};
use crate::lint::fix::Edit;
use crate::lint::libraries::MOST_ALIASES;
use crate::lint::scope::{self, Declaration};
use crate::lint::{Finding, Linter};
use crate::token::{TokenId, TokenKind};

impl Linter<'_> {
    fn made_final(&self, keyword: Option<TokenId>, ty: Option<NodeId>) -> Edits {
        let ast = self.ast;
        let edit = match (keyword, ty) {
            (Some(keyword), None) if ast.kind(keyword) == TokenKind::KwVar => {
                Edit::replace(self.token_start(keyword), self.stop(keyword), "final")
            }
            (None, Some(ty)) => Edit::insert(ast.offset(ty), "final "),
            _ => return None,
        };
        Some(vec![edit])
    }

    fn can_be_null(&self, mut ty: NodeId) -> bool {
        let ast = self.ast;
        for _ in 0..MOST_ALIASES {
            let text = ast.text(ty);
            let Node::NamedType(named) = ast.node(ty) else {
                return text.ends_with('?');
            };
            let name = ast.lexeme(named.name);
            if text.ends_with('?') || name == "FutureOr" {
                return text.contains('?');
            }
            let prefix = named.import_prefix.map(|prefix| ast.node(prefix));
            let prefix = match prefix {
                Some(Node::ImportPrefixReference(prefix)) => Some(ast.lexeme(prefix.name)),
                _ => None,
            };
            let declared = match prefix {
                None if matches!(name, "dynamic" | "void") => return false,
                None => self.resolve(ty, name),
                Some(_) => None,
            };
            let alias = match declared {
                None if prefix.is_none() && self.core_type(name).is_some() => return false,
                None => {
                    let libraries = self.libraries;
                    return !libraries.is_never_null(name, prefix, self.path, self.settings);
                }
                Some(Declaration::TypeParameter(_)) => return true,
                Some(Declaration::TopLevel(declared, _)) => ast.node(declared),
                Some(_) => return false,
            };
            let Node::GenericTypeAlias(alias) = alias else {
                return false;
            };
            ty = alias.ty;
        }
        true
    }

    fn loses_a_promotion(&self, root: NodeId) -> bool {
        let ast = self.ast;
        let mut is_found = false;
        scope::walk(ast, root, &mut |node| {
            is_found |= matches!(ast.node(node), Node::DeclaredVariablePattern(pattern)
                if pattern.ty.is_some_and(|ty| self.can_be_null(ty)));
        });
        is_found
    }

    pub(super) fn final_local(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (_, owner) = owners.owner(finding)?;
        for node in self.with_ancestors(owner) {
            return match ast.node(node) {
                Node::VariableDeclarationList(list) => {
                    let &[variable] = ast.list(list.variables) else {
                        return None;
                    };
                    let mut edits = match (list.late_keyword, list.keyword) {
                        (Some(late), None) => vec![Edit::insert(self.stop(late), " final")],
                        _ => self.made_final(list.keyword, list.ty)?,
                    };
                    let null = match ast.node(variable) {
                        Node::VariableDeclaration(variable) => variable
                            .initializer
                            .map(|value| self.unparenthesized(value)),
                        _ => None,
                    }
                    .filter(|&value| matches!(ast.node(value), Node::NullLiteral(_)));
                    if let Some(null) = null {
                        let (start, end) = (ast.offset(null), ast.end_offset(null));
                        edits.push(Edit::replace(start, end, "null"));
                    } else if list.ty.is_some_and(|ty| self.can_be_null(ty)) {
                        return None;
                    }
                    Some(edits)
                }
                Node::PatternVariableDeclaration(declaration)
                    if finding.end == self.stop(declaration.keyword) =>
                {
                    if self.loses_a_promotion(declaration.pattern) {
                        return None;
                    }
                    self.made_final(Some(declaration.keyword), None)
                }
                Node::DeclaredVariablePattern(pattern) => {
                    self.final_variable_pattern(node, pattern.keyword, pattern.ty)
                }
                Node::PatternVariableDeclaration(_) => None,
                _ => continue,
            };
        }
        None
    }

    fn is_in_another_case(&self, variable: NodeId, pattern: NodeId) -> bool {
        let ast = self.ast;
        let Node::DeclaredVariablePattern(variable) = ast.node(variable) else {
            return false;
        };
        let name = ast.lexeme(variable.name);
        let Some(case) = ast.parent(pattern) else {
            return false;
        };
        let Some(Node::SwitchStatement(statement)) = ast.parent(case).map(|node| ast.node(node))
        else {
            return false;
        };
        let members = ast.list(statement.members);
        let index = members.partition_point(|&member| ast.offset(member) < ast.offset(case));
        let shares_its_body = |member: &&NodeId| matches!(ast.node(**member), Node::SwitchPatternCase(case) if case.statements.is_empty());
        let before = members[..index].iter().rev().take_while(shares_its_body);
        let shared = members[index..].iter().take_while(shares_its_body).count();
        let after = members[index..].iter().skip(1).take(shared);
        before.chain(after).any(|&member| {
            let mut is_here = false;
            if let Node::SwitchPatternCase(case) = ast.node(member) {
                scope::walk(ast, case.guarded_pattern, &mut |node| {
                    is_here |= matches!(ast.node(node), Node::DeclaredVariablePattern(found)
                        if ast.lexeme(found.name) == name);
                });
            }
            is_here
        })
    }

    fn final_variable_pattern(
        &self,
        node: NodeId,
        keyword: Option<TokenId>,
        ty: Option<NodeId>,
    ) -> Edits {
        let ast = self.ast;
        if self.loses_a_promotion(node) {
            return None;
        }
        for ancestor in self.ancestors(node) {
            match ast.node(ancestor) {
                Node::GuardedPattern(_) if self.is_in_another_case(node, ancestor) => return None,
                Node::GuardedPattern(_) => break,
                Node::LogicalOrPattern(_) => return None,
                Node::ForEachPartsWithPattern(parts) => {
                    if self.loses_a_promotion(parts.pattern) {
                        return None;
                    }
                    return self.made_final(Some(parts.keyword), None);
                }
                _ => {}
            }
        }
        self.made_final(keyword, ty)
    }

    pub(super) fn final_loop(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (_, owner) = owners.owner(finding)?;
        self.with_ancestors(owner)
            .find_map(|node| match ast.node(node) {
                Node::DeclaredIdentifier(variable) => Some((variable.keyword, variable.ty)),
                Node::ForEachPartsWithPattern(parts) => {
                    let keyword = (!self.loses_a_promotion(parts.pattern)).then_some(parts.keyword);
                    Some((keyword, None))
                }
                _ => None,
            })
            .and_then(|(keyword, ty)| self.made_final(keyword, ty))
    }

    fn inner_const(&self, value: NodeId) -> Option<Option<TokenId>> {
        let ast = self.ast;
        let is_const = |&keyword: &TokenId| ast.kind(keyword) == TokenKind::KwConst;
        match ast.node(value) {
            Node::InstanceCreationExpression(creation) => {
                creation.keyword.filter(is_const).map(Some)
            }
            Node::ListLiteral(literal) => literal.const_keyword.map(Some),
            Node::SetOrMapLiteral(literal) => literal.const_keyword.map(Some),
            Node::BooleanLiteral(_)
            | Node::DoubleLiteral(_)
            | Node::IntegerLiteral(_)
            | Node::NullLiteral(_)
            | Node::SimpleIdentifier(_)
            | Node::SimpleStringLiteral(_)
            | Node::SymbolLiteral(_) => Some(None),
            Node::AdjacentStrings(strings) => ast
                .list(strings.strings)
                .iter()
                .all(|&string| matches!(ast.node(string), Node::SimpleStringLiteral(_)))
                .then_some(None),
            Node::PrefixExpression(prefix) => {
                let is_number = matches!(
                    ast.node(prefix.operand),
                    Node::IntegerLiteral(_) | Node::DoubleLiteral(_)
                );
                (is_number && ast.kind(prefix.operator) == TokenKind::Minus).then_some(None)
            }
            _ => None,
        }
    }

    fn can_be_dynamic(&self, name: NodeId) -> bool {
        let ast = self.ast;
        let declared = match self.bindings().target(name) {
            Some(target) => self.bindings().declaration(target),
            None => match self.resolve(name, ast.text(name)) {
                Some(Declaration::Member(member, _)) => match ast.node(member) {
                    Node::FieldDeclaration(field) => Some(field.fields),
                    _ => return false,
                },
                Some(Declaration::TopLevel(declared, _)) => match ast.node(declared) {
                    Node::VariableDeclaration(_) => ast.parent(declared),
                    _ => return false,
                },
                _ => None,
            },
        };
        let Some(Node::VariableDeclarationList(list)) = declared.map(|node| ast.node(node)) else {
            return true;
        };
        if let Some(ty) = list.ty {
            return self.core_type(ast.text(ty)).is_none();
        }
        let &[variable] = ast.list(list.variables) else {
            return true;
        };
        let Node::VariableDeclaration(variable) = ast.node(variable) else {
            return true;
        };
        let value = variable
            .initializer
            .map(|value| self.unparenthesized(value));
        value.is_none_or(|value| {
            let is_name = matches!(ast.node(value), Node::SimpleIdentifier(_));
            is_name || self.inner_const(value).is_none()
        })
    }

    pub(super) fn constant(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let node = owners.exact(ast, finding, |node| {
            matches!(node, Node::VariableDeclarationList(_))
        })?;
        let Node::VariableDeclarationList(list) = ast.node(node) else {
            return None;
        };
        let keyword = list.keyword.filter(|_| list.late_keyword.is_none())?;
        let mut edits = vec![Edit::replace(
            self.token_start(keyword),
            self.stop(keyword),
            "const",
        )];
        for &variable in ast.list(list.variables) {
            let Node::VariableDeclaration(variable) = ast.node(variable) else {
                return None;
            };
            let value = variable.initializer?;
            let is_name = matches!(ast.node(value), Node::SimpleIdentifier(_));
            if is_name && list.ty.is_some() && self.can_be_dynamic(value) {
                return None;
            }
            if let Some(inner) = self.inner_const(value)? {
                let next = self.token_start(ast.next(inner));
                edits.push(Edit::delete(self.token_start(inner), next));
            }
        }
        Some(edits)
    }

    pub(super) fn without_type_name(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (_, owner) = owners.owner(finding)?;
        let constructor = self
            .with_ancestors(owner)
            .find_map(|node| match ast.node(node) {
                Node::ConstructorDeclaration(constructor) => Some(constructor),
                _ => None,
            })?;
        let name = constructor.type_name?;
        let last = match constructor.name {
            None => ast.end(name),
            Some(name) if ast.lexeme(name) == "new" => name,
            Some(_) => constructor.period?,
        };
        let is_unnamed = Some(last) != constructor.period;
        let (start, end) = (ast.offset(name), self.stop(last));
        let edit = match constructor.new_keyword.or(constructor.factory_keyword) {
            Some(keyword) if is_unnamed => Edit::delete(self.stop(keyword), end),
            Some(_) => Edit::delete(start, end),
            None => Edit::replace(start, end, if is_unnamed { "new" } else { "new " }),
        };
        Some(vec![edit])
    }
}
