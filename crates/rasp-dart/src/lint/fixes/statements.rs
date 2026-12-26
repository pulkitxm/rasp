use super::{Edits, Owners};
use crate::ast::{Node, NodeId};
use crate::lint::fix::Edit;
use crate::lint::{Finding, Linter};
use crate::token::TokenKind;

const INDENT: &str = "  ";

impl Linter<'_> {
    fn without_lines(&self, node: NodeId) -> Edit {
        let ast = self.ast;
        let offset = ast.offset(node);
        let (start, end) = self.lines(offset, ast.end_offset(node));
        let is_last = ast.line(end) > ast.line(ast.end_offset(node));
        if start == self.line_start(start) && !is_last {
            Edit::delete(offset, end)
        } else {
            Edit::delete(start, end)
        }
    }

    pub(super) fn leaves_a_comment(&self, start: u32, end: u32) -> bool {
        let ast = self.ast;
        let is_first_on_line = |offset: u32| self.blank_before(offset) == self.line_start(offset);
        let comments = &ast.comments;
        let first = comments.partition_point(|comment| comment.end <= start);
        let before = first.checked_sub(1).map(|before| comments[before]);
        let is_about_it = before.is_some_and(|comment| {
            let gap = ast.line(start) - ast.line(comment.end);
            let is_beside = gap == 0 && self.blank_before(start) == comment.end;
            is_beside || gap == 1 && is_first_on_line(comment.offset) && is_first_on_line(start)
        });
        let after = comments[first..]
            .iter()
            .find(|comment| comment.offset >= end);
        let is_behind = after.is_some_and(|comment| ast.line(comment.offset) == ast.line(end));
        is_about_it || is_behind && is_first_on_line(start)
    }

    pub(super) fn without_node(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let node = owners.exact(self.ast, finding, |_| true)?;
        self.without_statement(node)
    }

    fn without_statement(&self, node: NodeId) -> Edits {
        let ast = self.ast;
        let is_safe = !self.leaves_a_comment(ast.offset(node), ast.end_offset(node));
        is_safe.then(|| vec![self.without_lines(node)])
    }

    pub(super) fn without_primary_body(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let (_, node) = owners.owner(finding)?;
        let is_body = matches!(self.ast.node(node), Node::PrimaryConstructorBody(_));
        self.without_statement(node).filter(|_| is_body)
    }

    pub(super) fn separate_declarations(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (_, owner) = owners.owner(finding)?;
        let list = ast.parent(owner)?;
        let Node::VariableDeclarationList(variables) = ast.node(list) else {
            return None;
        };
        let declaration = ast.parent(list)?;
        let can_be_two = match ast.node(declaration) {
            Node::FieldDeclaration(field) => field.metadata.is_empty(),
            Node::TopLevelVariableDeclaration(variable) => variable.metadata.is_empty(),
            Node::VariableDeclarationStatement(_) => {
                variables.metadata.is_empty()
                    && ast.parent(declaration).is_some_and(|parent| {
                        matches!(
                            ast.node(parent),
                            Node::Block(_)
                                | Node::SwitchCase(_)
                                | Node::SwitchDefault(_)
                                | Node::SwitchPatternCase(_)
                        )
                    })
            }
            _ => false,
        };
        let after = ast.comments_before(ast.next(ast.end(declaration))).first();
        let has_comment = after.is_some_and(|comment| {
            ast.line(comment.offset) == ast.line(ast.end_offset(declaration))
        });
        if !can_be_two || has_comment || !ast.comments_before(ast.begin(declaration)).is_empty() {
            return None;
        }
        let variables = ast.list(variables.variables);
        let start = ast.offset(declaration);
        let ty = self.stop(ast.previous(ast.begin(*variables.first()?)));
        let words = &ast.source[start as usize..ty as usize];
        let between = format!(";{}{}{words} ", self.eol(), self.line_prefix(start));
        let edits = variables.windows(2).map(|pair| {
            Edit::replace(
                ast.end_offset(pair[0]),
                ast.offset(pair[1]),
                between.as_str(),
            )
        });
        let copied = Edit::replace(start, ty, words);
        Some(std::iter::once(copied).chain(edits).collect())
    }

    pub(super) fn trailing_comma_fix(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let (close, _) = owners.owner(finding)?;
        let last = self.stop(self.ast.previous(close));
        Some(vec![Edit::insert(last, ",")])
    }

    pub(super) fn empty_else(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (semicolon, empty) = owners.owner(finding)?;
        let Node::IfStatement(statement) = ast.node(ast.parent(empty)?) else {
            return None;
        };
        let keyword = statement.else_keyword?;
        let (start, end) = self.lines(self.token_start(keyword), finding.end);
        let is_dangling = ast.kind(ast.next(semicolon)) == TokenKind::KwElse;
        (!is_dangling).then(|| vec![Edit::delete(start, end)])
    }

    pub(super) fn block(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let statement = owners.exact(ast, finding, |node| !node.is_expression())?;
        let owner = ast.parent(statement)?;
        let (before, after) = match ast.node(owner) {
            Node::DoStatement(node) => (node.do_keyword, Some(node.while_keyword)),
            Node::ForStatement(node) => (node.right_parenthesis, None),
            Node::WhileStatement(node) => (node.right_parenthesis, None),
            Node::IfStatement(node) => {
                let is_alternative = ast.parent(owner).is_some_and(|parent| {
                    matches!(ast.node(parent), Node::IfStatement(outer)
                        if outer.else_statement == Some(owner))
                });
                if is_alternative {
                    return None;
                }
                if node.then_statement == statement {
                    (node.right_parenthesis, node.else_keyword)
                } else {
                    (node.else_keyword?, None)
                }
            }
            _ => return None,
        };
        let eol = self.eol();
        let prefix = self.line_prefix(ast.offset(owner));
        let first = ast.comments_before(ast.begin(statement)).first();
        let first = first.map_or(finding.start, |comment| comment.offset);
        let next = ast.next(ast.end(statement));
        let end = ast
            .comments_before(next)
            .first()
            .filter(|comment| ast.line(comment.offset) == ast.line(finding.end))
            .map_or(finding.end, |comment| comment.end);
        let close = match after {
            Some(after) => Edit::replace(end, self.token_start(after), format!("{eol}{prefix}}} ")),
            None => Edit::insert(end, format!("{eol}{prefix}}}")),
        };
        let open = format!(" {{{eol}{prefix}{INDENT}");
        Some(vec![Edit::replace(self.stop(before), first, open), close])
    }

    pub(super) fn empty_statement(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let (semicolon, statement) = owners.owner(finding)?;
        if let Node::Block(_) = ast.node(ast.parent(statement)?) {
            if self.leaves_a_comment(finding.start, finding.end) {
                return None;
            }
            let (start, end) = self.lines(finding.start, finding.end);
            return Some(vec![Edit::delete(start, end)]);
        }
        let before = self.stop(ast.previous(semicolon));
        Some(vec![Edit::replace(before, finding.end, " {}")])
    }

    pub(super) fn only_statement(&self, mut statement: NodeId) -> Option<NodeId> {
        while let Node::Block(block) = self.ast.node(statement) {
            statement = *self.ast.list(block.statements).first()?;
        }
        Some(statement)
    }

    pub(super) fn rethrow_edits(&self, owners: &Owners<'_>, finding: &Finding) -> Edits {
        let ast = self.ast;
        let is_throw = |node: &Node| matches!(node, Node::ThrowExpression(_));
        let node = owners.exact(ast, finding, is_throw)?;
        let Node::ThrowExpression(throw) = ast.node(node) else {
            return None;
        };
        let Node::ExpressionStatement(_) = ast.node(ast.parent(node)?) else {
            return None;
        };
        let outer = self.ancestor(node, |node| {
            matches!(
                node,
                Node::CatchClause(_) | Node::BlockFunctionBody(_) | Node::ExpressionFunctionBody(_)
            )
        })?;
        let Node::CatchClause(clause) = ast.node(outer) else {
            return None;
        };
        let Node::CatchClauseParameter(parameter) = ast.node(clause.exception_parameter?) else {
            return None;
        };
        let bindings = self.bindings();
        let is_kept = bindings.target(self.unparenthesized(throw.expression))
            == Some(parameter.name)
            && !bindings.is_changed(parameter.name);
        is_kept.then(|| vec![Edit::replace(finding.start, finding.end, "rethrow")])
    }
}
