use oxc_ast::{
    AstKind,
    ast::{
        AwaitExpression, BindingPattern, CallExpression, Expression, ForOfStatement,
        IdentifierReference, ImportExpression, NewExpression, SimpleAssignmentTarget, Statement,
        TaggedTemplateExpression, UnaryExpression, VariableDeclarationKind, YieldExpression,
    },
};
use oxc_ast_visit::{VisitJs, walk_js};
use oxc_semantic::SymbolId;
use oxc_syntax::operator::UnaryOperator;

use super::const_eval::is_surely_new;
use crate::{
    ast_util::{
        get_symbol_id_of_variable, is_method_call, is_new_expression, variable_declaration_kind,
    },
    context::LintContext,
};

const ONLY_READ: [&str; 2] = ["console", "Math"];
const COLLECT: [&str; 4] = ["add", "push", "set", "unshift"];

pub(super) fn may_change_what_it_runs_over<'a>(
    for_of: &ForOfStatement<'a>,
    iterated: &Expression<'a>,
    ctx: &LintContext<'a>,
) -> bool {
    if is_surely_new(iterated) {
        return false;
    }
    let is_empty = match &for_of.body {
        Statement::EmptyStatement(_) => true,
        Statement::BlockStatement(block) => block.body.is_empty(),
        _ => false,
    };
    if for_of.r#await && !is_empty {
        return true;
    }
    let mut body = Body { iterated, ctx, may_change: false };
    body.visit_statement(&for_of.body);
    body.may_change
}

struct Body<'a, 'b> {
    iterated: &'b Expression<'a>,
    ctx: &'b LintContext<'a>,
    may_change: bool,
}

fn is_collection(made: &Expression<'_>) -> bool {
    match made.get_inner_expression() {
        Expression::ArrayExpression(_) => true,
        Expression::NewExpression(new) => {
            is_new_expression(new, &["Array", "Map", "Set"], None, None)
        }
        _ => false,
    }
}

impl<'a> Body<'a, '_> {
    fn is_global(&self, name: &IdentifierReference<'a>) -> bool {
        self.ctx.is_reference_to_global_variable(name)
    }

    fn is_made_by_a_const(&self, symbol: SymbolId) -> bool {
        let node = self.ctx.symbol_declaration(symbol);
        let AstKind::VariableDeclarator(made) = node.kind() else {
            return false;
        };
        variable_declaration_kind(made, self.ctx.nodes()) == Some(VariableDeclarationKind::Const)
            && matches!(made.id, BindingPattern::BindingIdentifier(_))
            && made.init.as_ref().is_some_and(is_collection)
    }

    fn is_a_parameter_known_before(&self, symbol: SymbolId, other: SymbolId) -> bool {
        let scoping = self.ctx.scoping();
        let scope = scoping.symbol_scope_id(symbol);
        matches!(self.ctx.symbol_declaration(symbol).kind(), AstKind::FormalParameter(_))
            && !scoping.symbol_is_mutated(symbol)
            && scoping.scope_ancestors(scoping.symbol_scope_id(other)).any(|above| above == scope)
    }

    fn fills_another_collection(&self, call: &CallExpression<'a>) -> bool {
        if !is_method_call(call, None, Some(&COLLECT), None, None) {
            return false;
        }
        let object =
            call.callee.get_member_expr().map(|member| member.object().get_inner_expression());
        let (Some(Expression::Identifier(filled)), Expression::Identifier(iterated)) =
            (object, self.iterated.get_inner_expression())
        else {
            return false;
        };
        let symbol_of = |name| get_symbol_id_of_variable(name, self.ctx.semantic());
        let (Some(filled), Some(iterated)) = (symbol_of(filled), symbol_of(iterated)) else {
            return false;
        };
        filled != iterated
            && self.is_made_by_a_const(filled)
            && (self.is_made_by_a_const(iterated)
                || self.is_a_parameter_known_before(iterated, filled))
    }

    fn only_reads(&self, call: &CallExpression<'a>) -> bool {
        let object =
            call.callee.get_member_expr().map(|member| member.object().get_inner_expression());
        matches!(object, Some(Expression::Identifier(name))
            if ONLY_READ.contains(&name.name.as_str()) && self.is_global(name))
    }
}

impl<'a> VisitJs<'a> for Body<'a, '_> {
    fn visit_call_expression(&mut self, call: &CallExpression<'a>) {
        self.may_change |= !self.only_reads(call) && !self.fills_another_collection(call);
        walk_js::walk_call_expression(self, call);
    }

    fn visit_new_expression(&mut self, _: &NewExpression<'a>) {
        self.may_change = true;
    }

    fn visit_tagged_template_expression(&mut self, _: &TaggedTemplateExpression<'a>) {
        self.may_change = true;
    }

    fn visit_import_expression(&mut self, _: &ImportExpression<'a>) {
        self.may_change = true;
    }

    fn visit_await_expression(&mut self, _: &AwaitExpression<'a>) {
        self.may_change = true;
    }

    fn visit_yield_expression(&mut self, _: &YieldExpression<'a>) {
        self.may_change = true;
    }

    fn visit_for_of_statement(&mut self, for_of: &ForOfStatement<'a>) {
        self.may_change |= for_of.r#await;
        walk_js::walk_for_of_statement(self, for_of);
    }

    fn visit_unary_expression(&mut self, unary: &UnaryExpression<'a>) {
        self.may_change |= unary.operator == UnaryOperator::Delete;
        walk_js::walk_unary_expression(self, unary);
    }

    fn visit_simple_assignment_target(&mut self, target: &SimpleAssignmentTarget<'a>) {
        self.may_change |= !matches!(target, SimpleAssignmentTarget::AssignmentTargetIdentifier(_));
        walk_js::walk_simple_assignment_target(self, target);
    }
}
