/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use super::declarations::Declaration;
use super::{
    BlankLine, BlockStyle, COLLAPSED_BLOCK, Data, Declares, Direction, Id, LOOP_BLOCK, PLAIN_BLOCK,
    Visitor, ZERO,
};
use crate::ast::Variable;

impl<'a, 's> Visitor<'a, 's> {
    pub(super) fn visit_statement_node(&mut self, id: Id, data: &'a Data<'s>) {
        match data {
            Data::Block { .. } => self.visit_block(id, PLAIN_BLOCK),
            Data::DefaultCaseLabel => self.token("default"),
            Data::ConstantCaseLabel { expr } => self.scan(*expr),
            Data::PatternCaseLabel { pattern } => self.scan(*pattern),
            _ => {
                self.sync(id);
                self.visit_statement_body(id, data);
            }
        }
    }

    fn visit_statement_body(&mut self, id: Id, data: &'a Data<'s>) {
        match data {
            Data::EmptyStatement => self.drop_empty_declarations(),
            Data::ExpressionStatement { expr } => {
                self.scan(*expr);
                self.token(";");
            }
            Data::If { .. } => self.visit_if(id),
            Data::While { condition, body } => {
                self.token("while");
                self.header(*condition);
                self.visit_statement(*body, LOOP_BLOCK);
            }
            Data::DoWhile { body, condition } => {
                self.token("do");
                self.visit_statement(
                    *body,
                    BlockStyle {
                        trailing_blank: true,
                        ..LOOP_BLOCK
                    },
                );
                if self.is_block(*body) {
                    self.builder.space();
                } else {
                    self.builder.break_op(" ");
                }
                self.token("while");
                self.builder.space();
                self.token("(");
                self.scan(self.skip_paren(*condition));
                self.token(")");
                self.token(";");
            }
            Data::For {
                init,
                condition,
                update,
                body,
            } => {
                self.token("for");
                self.builder.space();
                self.token("(");
                self.builder.header_start();
                self.visit_for_header(init, *condition, update);
                self.builder.header_end();
                self.token(")");
                self.visit_statement(*body, LOOP_BLOCK);
            }
            Data::ForEach {
                variable,
                expr,
                body,
            } => {
                self.builder.open(ZERO);
                self.token("for");
                self.builder.space();
                self.token("(");
                self.builder.header_start();
                self.builder.open(ZERO);
                self.visit_to_declare(*variable, Declares::Other, Some(*expr), ":", None);
                self.builder.close();
                self.builder.header_end();
                self.token(")");
                self.builder.close();
                self.visit_statement(*body, LOOP_BLOCK);
            }
            Data::Labeled { label, body } => {
                self.builder.open(ZERO);
                self.token(label);
                self.token(":");
                self.builder.forced_break();
                self.builder.close();
                self.scan(*body);
            }
            Data::Switch { selector, cases } => self.visit_switch(*selector, cases),
            Data::Case { .. } => self.visit_case(data),
            Data::Synchronized { expr, block } => {
                self.token("synchronized");
                self.builder.space();
                self.token("(");
                self.builder.header_start();
                self.builder.open(self.plus(4));
                self.builder.break_op("");
                self.scan(self.skip_paren(*expr));
                self.builder.close();
                self.builder.header_end();
                self.token(")");
                self.builder.space();
                self.scan(*block);
            }
            Data::Try {
                resources,
                block,
                catches,
                finally,
            } => self.visit_try(resources, *block, catches, *finally),
            _ => self.visit_jump(data),
        }
    }

    fn visit_jump(&mut self, data: &'a Data<'s>) {
        match data {
            Data::Return { expr } => {
                self.token("return");
                if let Some(expr) = expr {
                    self.builder.space();
                    self.scan(*expr);
                }
                self.token(";");
            }
            Data::Throw { expr } => {
                self.token("throw");
                self.builder.space();
                self.scan(*expr);
                self.token(";");
            }
            Data::Yield { expr } => {
                self.token("yield");
                self.builder.space();
                self.scan(*expr);
                self.token(";");
            }
            Data::Break { label } => {
                self.builder.open(self.plus(4));
                self.token("break");
                if let Some(label) = label {
                    self.builder.break_op(" ");
                    self.token(label);
                }
                self.builder.close();
                self.token(";");
            }
            Data::Continue { label } => {
                self.builder.open(self.plus(4));
                self.token("continue");
                if let Some(label) = label {
                    self.builder.break_op(" ");
                    self.token(label);
                }
                self.token(";");
                self.builder.close();
            }
            Data::Assert { condition, detail } => {
                self.builder.open(ZERO);
                self.token("assert");
                self.builder.space();
                self.builder
                    .open(if detail.is_some() { self.plus(4) } else { ZERO });
                self.builder.fence_comments();
                self.scan(*condition);
                if let Some(detail) = detail {
                    self.builder.break_op(" ");
                    self.token(":");
                    self.builder.space();
                    self.scan(*detail);
                }
                self.builder.close();
                self.builder.close();
                self.token(";");
            }
            _ => {}
        }
    }

    fn header(&mut self, condition: Id) {
        self.builder.space();
        self.token("(");
        self.builder.header_start();
        self.scan(self.skip_paren(condition));
        self.builder.header_end();
        self.token(")");
    }

    fn visit_if(&mut self, id: Id) {
        let mut clauses = Vec::new();
        let mut last_else = None;
        let mut next = Some(id);
        while let Some(id) = next {
            let Data::If {
                condition,
                then,
                otherwise,
            } = self.data(id)
            else {
                last_else = Some(id);
                break;
            };
            clauses.push((*condition, *then));
            next = *otherwise;
        }
        self.builder.open(ZERO);
        let mut after_block = false;
        for (at, (condition, then)) in clauses.iter().enumerate() {
            if at > 0 {
                self.before_else(after_block);
                self.builder.space();
            }
            self.token("if");
            self.header(*condition);
            self.visit_statement(
                *then,
                BlockStyle {
                    collapse_empty: clauses.len() == 1 && last_else.is_none(),
                    leading_blank: true,
                    trailing_blank: at + 1 < clauses.len() || last_else.is_some(),
                },
            );
            after_block = self.is_block(*then);
        }
        if let Some(last_else) = last_else {
            self.before_else(after_block);
            self.visit_statement(
                last_else,
                BlockStyle {
                    leading_blank: true,
                    ..PLAIN_BLOCK
                },
            );
        }
        self.builder.close();
    }

    fn before_else(&mut self, after_block: bool) {
        if after_block {
            self.builder.space();
        } else {
            self.builder.forced_break();
        }
        self.token("else");
    }

    fn visit_for_header(&mut self, init: &[Id], condition: Option<Id>, update: &[Id]) {
        self.builder.open(self.plus(4));
        self.builder.fence_comments();
        let expressions = init
            .first()
            .is_some_and(|first| matches!(self.data(*first), Data::ExpressionStatement { .. }));
        self.builder.open(if init.len() > 1 && expressions {
            self.plus(4)
        } else {
            ZERO
        });
        match init.first().map(|first| self.data(*first)) {
            None => self.token(";"),
            Some(Data::Variable(_)) => {
                self.visit_variables(init, Declares::Other, Direction::Horizontal);
            }
            Some(_) => {
                self.builder.open(ZERO);
                for (at, statement) in init.iter().enumerate() {
                    if at > 0 {
                        self.token(",");
                        self.builder.break_op(" ");
                    }
                    self.scan(self.statement_expression(*statement));
                }
                self.token(";");
                self.builder.close();
            }
        }
        self.builder.close();
        self.builder.break_op(" ");
        if let Some(condition) = condition {
            self.scan(condition);
        }
        self.token(";");
        if update.is_empty() {
            self.builder.space();
        } else {
            self.builder.break_op(" ");
            self.builder.open(if update.len() <= 1 {
                ZERO
            } else {
                self.plus(4)
            });
            for (at, statement) in update.iter().enumerate() {
                if at > 0 {
                    self.token(",");
                    self.builder.break_to_fill(" ");
                }
                self.scan(self.statement_expression(*statement));
            }
            self.builder.guess_token(";");
            self.builder.close();
        }
        self.builder.close();
    }

    fn statement_expression(&self, id: Id) -> Id {
        match self.data(id) {
            Data::ExpressionStatement { expr } => *expr,
            _ => id,
        }
    }

    pub(super) fn visit_switch(&mut self, selector: Id, cases: &[Id]) {
        self.token("switch");
        self.header(selector);
        self.builder.space();
        self.open_brace();
        self.blank_line(BlankLine::No);
        self.builder.open(self.plus(2));
        for (at, case) in cases.iter().enumerate() {
            if at > 0 {
                self.blank_line(BlankLine::Preserve);
            }
            self.scan(*case);
        }
        self.builder.close();
        self.builder.forced_break();
        self.blank_line(BlankLine::No);
        if !cases.is_empty() {
            self.mark();
        }
        let four = self.plus(4);
        self.builder.token_with("}", four, None);
    }

    fn visit_case(&mut self, data: &'a Data<'s>) {
        let Data::Case {
            labels,
            guard,
            rule,
            statements,
            body,
        } = data
        else {
            return;
        };
        self.mark();
        self.builder.forced_break();
        self.builder.open(if *rule { self.plus(4) } else { ZERO });
        let default = matches!(labels.as_slice(), [label]
            if matches!(self.data(*label), Data::DefaultCaseLabel));
        if default {
            self.token("default");
        } else {
            self.token("case");
            self.builder.open(ZERO);
            self.builder.space();
            self.separated(labels, ",", " ");
            self.builder.close();
        }
        if let Some(guard) = guard {
            self.builder.break_to_fill(" ");
            self.token("when");
            self.builder.space();
            self.scan(*guard);
        }
        let Some(body) = body.filter(|_| *rule) else {
            self.token(":");
            self.builder.open(self.plus(2));
            self.visit_statements(statements);
            self.builder.close();
            self.builder.close();
            return;
        };
        self.builder.space();
        self.builder.op("->");
        if self.is_block(body) {
            self.builder.close();
            self.builder.space();
            self.visit_block(body, COLLAPSED_BLOCK);
        } else {
            self.builder.break_op(" ");
            self.scan(body);
            self.builder.close();
        }
        self.builder.guess_token(";");
    }

    fn visit_try(&mut self, resources: &[Id], block: Id, catches: &[Id], finally: Option<Id>) {
        self.builder.open(ZERO);
        self.token("try");
        self.builder.space();
        if !resources.is_empty() {
            self.visit_resources(resources);
        }
        let trailing = !catches.is_empty() || finally.is_some();
        self.visit_block(
            block,
            BlockStyle {
                collapse_empty: !trailing,
                leading_blank: true,
                trailing_blank: trailing,
            },
        );
        for (at, clause) in catches.iter().enumerate() {
            self.visit_catch(*clause, at + 1 < catches.len() || finally.is_some());
        }
        if let Some(finally) = finally {
            self.builder.space();
            self.token("finally");
            self.builder.space();
            self.visit_block(
                finally,
                BlockStyle {
                    leading_blank: true,
                    ..PLAIN_BLOCK
                },
            );
        }
        self.builder.close();
    }

    fn visit_resources(&mut self, resources: &[Id]) {
        self.token("(");
        self.builder.header_start();
        self.builder.open(if resources.len() > 1 {
            self.plus(4)
        } else {
            ZERO
        });
        self.builder.fence_comments();
        for (at, resource) in resources.iter().enumerate() {
            if at > 0 {
                self.builder.forced_break();
            }
            if let Data::Variable(variable) = self.data(*resource) {
                let direction = self.field_annotation_direction(variable.modifiers);
                self.declare_parameter(variable, "=", direction);
            } else {
                self.scan(*resource);
            }
            self.resource_separator();
        }
        self.resource_separator();
        self.token(")");
        self.builder.close();
        self.builder.header_end();
        self.builder.space();
    }

    fn resource_separator(&mut self) {
        if self.builder.peek() == ";" {
            self.token(";");
            self.builder.space();
        }
    }

    #[expect(
        clippy::branches_sharing_code,
        reason = "each branch keeps its whole sequence together"
    )]
    fn visit_catch(&mut self, id: Id, trailing_blank: bool) {
        let Data::Catch { param, block } = self.data(id) else {
            return;
        };
        let Data::Variable(variable) = self.data(*param) else {
            return;
        };
        self.sync(id);
        self.builder.space();
        self.token("catch");
        self.builder.space();
        self.token("(");
        self.builder.open(self.plus(4));
        self.builder.fence_comments();
        if let Some(Data::UnionType { alternatives }) = variable.ty.map(|ty| self.data(ty)) {
            self.builder.open(ZERO);
            self.visit_union(*param, variable, alternatives);
            self.builder.close();
        } else {
            self.builder.break_to_fill("");
            self.builder.open(ZERO);
            self.scan(*param);
            self.builder.close();
        }
        self.builder.close();
        self.token(")");
        self.builder.space();
        self.visit_block(
            *block,
            BlockStyle {
                collapse_empty: false,
                leading_blank: true,
                trailing_blank,
            },
        );
    }

    fn visit_union(&mut self, id: Id, variable: &Variable<'s>, alternatives: &[Id]) {
        let Some((last, others)) = alternatives.split_last() else {
            return;
        };
        self.builder.open(ZERO);
        self.sync(id);
        self.visit_and_break_modifiers(variable.modifiers, Direction::Horizontal);
        for (at, ty) in others.iter().enumerate() {
            if at > 0 {
                self.union_bar();
            }
            self.scan(*ty);
        }
        self.union_bar();
        self.declare_one(Declaration {
            declares: Declares::Other,
            direction: Direction::Horizontal,
            modifiers: None,
            ty: Some(*last),
            name: variable.name,
            equals: "=",
            init: variable.init,
            trailing: None,
            receiver: None,
            with_dims: None,
        });
        self.builder.close();
    }

    fn union_bar(&mut self) {
        self.builder.break_op(" ");
        self.token("|");
        self.builder.space();
    }

    fn visit_statement(&mut self, id: Id, style: BlockStyle) {
        self.sync(id);
        if self.is_block(id) {
            self.builder.space();
            self.visit_block(id, style);
        } else {
            self.builder.open(self.plus(2));
            self.builder.break_op(" ");
            self.scan(id);
            self.builder.close();
        }
    }

    pub(super) fn visit_block(&mut self, id: Id, style: BlockStyle) {
        let Data::Block {
            is_static,
            statements,
        } = self.data(id)
        else {
            return;
        };
        self.sync(id);
        if *is_static {
            self.token("static");
            self.builder.space();
        }
        if style.collapse_empty && statements.is_empty() {
            if self.builder.peek() == ";" {
                self.token(";");
            } else {
                self.open_brace();
                self.blank_line(BlankLine::No);
                self.close_brace();
            }
            return;
        }
        let blank = |allowed| {
            if allowed {
                BlankLine::Preserve
            } else {
                BlankLine::No
            }
        };
        self.builder.open(ZERO);
        self.builder.open(self.plus(2));
        self.open_brace();
        self.blank_line(blank(style.leading_blank));
        self.visit_statements(statements);
        self.builder.close();
        self.builder.forced_break();
        self.builder.close();
        self.blank_line(blank(style.trailing_blank));
        self.mark();
        self.close_brace();
    }
}
