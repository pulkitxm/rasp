/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use super::types::Dims;
use super::{BinaryOp, COLLAPSED_BLOCK, Data, Declares, Direction, Id, UnaryOp, Visitor, ZERO};
use crate::ast::LiteralKind;
use crate::layout::{Break, BreakMode, Indent};
use crate::literal::{TEXT_BLOCK_DELIMITER, strip_indent};
use crate::text::span;
use crate::text::{is_java_whitespace, lines};
use std::collections::VecDeque;

impl BinaryOp {
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Or => "||",
            Self::And => "&&",
            Self::BitOr => "|",
            Self::BitXor => "^",
            Self::BitAnd => "&",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::Less => "<",
            Self::LessEqual => "<=",
            Self::Greater => ">",
            Self::GreaterEqual => ">=",
            Self::ShiftLeft => "<<",
            Self::ShiftRight => ">>",
            Self::UnsignedShiftRight => ">>>",
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Remainder => "%",
        }
    }

    #[must_use]
    pub const fn precedence(self) -> u8 {
        match self {
            Self::Or => 1,
            Self::And => 2,
            Self::BitOr => 3,
            Self::BitXor => 4,
            Self::BitAnd => 5,
            Self::Equal | Self::NotEqual => 6,
            Self::Less | Self::LessEqual | Self::Greater | Self::GreaterEqual => 7,
            Self::ShiftLeft | Self::ShiftRight | Self::UnsignedShiftRight => 8,
            Self::Plus | Self::Minus => 9,
            Self::Multiply | Self::Divide | Self::Remainder => 10,
        }
    }
}

impl UnaryOp {
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::Plus => "+",
            Self::Minus => "-",
            Self::Not => "!",
            Self::Complement => "~",
            Self::PreIncrement | Self::PostIncrement => "++",
            Self::PreDecrement | Self::PostDecrement => "--",
        }
    }

    #[must_use]
    pub const fn is_postfix(self) -> bool {
        matches!(self, Self::PostIncrement | Self::PostDecrement)
    }
}

#[expect(
    variant_size_differences,
    reason = "boxing the large variant would cost an allocation on a hot path"
)]
enum Step {
    Visit(Id),
    Operator(BinaryOp),
}

impl<'a, 's> Visitor<'a, 's> {
    pub(super) fn visit_expression(&mut self, id: Id, data: &'a Data<'s>) {
        match data {
            Data::Identifier { name } => {
                self.sync(id);
                self.token(name);
            }
            Data::MemberSelect { .. } | Data::ArrayAccess { .. } => {
                self.sync(id);
                self.visit_dot(id);
            }
            Data::MethodInvocation { .. } => {
                self.sync(id);
                if !self.handle_log_statement(id) {
                    self.visit_dot(id);
                }
            }
            Data::Parenthesized { expr } => {
                self.token("(");
                self.scan(*expr);
                self.token(")");
            }
            Data::MemberReference {
                expr,
                type_args,
                name,
                is_new,
            } => {
                self.builder.open(self.plus(4));
                self.scan(*expr);
                self.builder.break_op("");
                self.builder.op("::");
                self.add_type_arguments(type_args, self.plus(4));
                self.token(if *is_new { "new" } else { name });
                self.builder.close();
            }
            Data::NewArray {
                ty,
                dimensions,
                annotations,
                dim_annotations,
                initializers,
            } => {
                if let Some(ty) = ty {
                    let mut dims: Dims = VecDeque::from([annotations.clone()]);
                    dims.extend(dim_annotations.iter().cloned());
                    self.visit_new_array(*ty, dimensions, dims);
                }
                if let Some(initializers) = initializers {
                    if ty.is_some() {
                        self.builder.space();
                    }
                    self.visit_array_initializer(initializers);
                }
            }
            Data::DeconstructionPattern {
                deconstructor,
                patterns,
            } => {
                self.scan(*deconstructor);
                self.builder.open(self.plus(4));
                self.token("(");
                self.builder.break_op("");
                self.separated(patterns, ",", " ");
                self.builder.close();
                self.token(")");
            }
            _ => {
                self.sync(id);
                self.visit_operator(id, data);
            }
        }
    }

    fn visit_operator(&mut self, id: Id, data: &'a Data<'s>) {
        match data {
            Data::Assignment { target, value } => self.visit_assignment(*target, "=", *value),
            Data::CompoundAssignment { op, target, value } => {
                self.visit_assignment(*target, &format!("{}=", op.text()), *value);
            }
            Data::Unary { op, expr } => self.visit_unary(*op, *expr),
            Data::Binary { op, .. } => self.visit_binary(id, op.precedence()),
            Data::Conditional {
                condition,
                then,
                otherwise,
            } => {
                self.builder.open(self.plus(4));
                self.scan(*condition);
                for (token, branch) in [("?", then), (":", otherwise)] {
                    self.builder.break_op(" ");
                    self.token(token);
                    self.builder.space();
                    self.scan(*branch);
                }
                self.builder.close();
            }
            Data::TypeCast { ty, expr } => {
                self.builder.open(self.plus(4));
                self.token("(");
                self.scan(*ty);
                self.token(")");
                self.builder.break_op(" ");
                self.scan(*expr);
                self.builder.close();
            }
            Data::InstanceOf { expr, target } => {
                self.builder.open(self.plus(4));
                self.scan(*expr);
                self.builder.break_op(" ");
                self.builder.open(ZERO);
                self.token("instanceof");
                self.builder.break_op(" ");
                self.scan(*target);
                self.builder.close();
                self.builder.close();
            }
            Data::Lambda { params, body } => self.visit_lambda(id, params, *body),
            Data::Literal { kind } => self.visit_literal(id, *kind),
            Data::NewClass {
                enclosing,
                type_args,
                ty,
                args,
                body,
            } => {
                self.builder.open(ZERO);
                if let Some(enclosing) = enclosing {
                    self.scan(*enclosing);
                    self.builder.break_op("");
                    self.token(".");
                }
                self.token("new");
                self.builder.space();
                self.add_type_arguments(type_args, self.plus(4));
                if let Some(class) = body.and_then(|body| self.class_body(body)) {
                    let split =
                        self.split_modifiers(class.modifiers, self.annotations_of(class.modifiers));
                    let annotations = self.visit_modifiers(split, Direction::Horizontal, None);
                    self.visit_annotations(&annotations, true);
                    self.do_not_hug(id);
                }
                self.scan(*ty);
                self.add_arguments(args, self.plus(4), ZERO);
                self.builder.close();
                if let Some(class) = body.and_then(|body| self.class_body(body)) {
                    self.body_declarations(&class.members, true, true);
                }
            }
            Data::SwitchExpression { selector, cases } => self.visit_switch(*selector, cases),
            Data::BindingPattern { variable } => {
                if let Data::Variable(variable) = self.data(*variable) {
                    self.declare_parameter(variable, "", Direction::Horizontal);
                }
            }
            _ => {}
        }
    }

    fn visit_assignment(&mut self, target: Id, op: &str, value: Id) {
        self.builder.open(self.plus(4));
        self.scan(target);
        self.builder.space();
        self.builder.op(op);
        self.builder.break_op(" ");
        self.scan(value);
        self.builder.close();
    }

    fn visit_unary(&mut self, op: UnaryOp, expr: Id) {
        if op.is_postfix() {
            self.scan(expr);
            self.builder.op(op.text());
            return;
        }
        self.builder.op(op.text());
        if matches!(op, UnaryOp::Minus | UnaryOp::Plus) && self.is_prefix_operator(expr) {
            self.builder.space();
        }
        self.scan(expr);
    }

    fn is_prefix_operator(&self, id: Id) -> bool {
        match self.data(id) {
            Data::Unary { op, .. } => !op.is_postfix(),
            Data::Literal { .. } => self.source_of(id).starts_with('-'),
            _ => false,
        }
    }

    fn source_of(&self, id: Id) -> &'s str {
        let node = self.node(id);
        span(self.builder.input.source, node.start, node.end)
    }

    fn visit_binary(&mut self, id: Id, precedence: u8) {
        let mut operands = Vec::new();
        let mut operators = Vec::new();
        let mut steps = vec![Step::Visit(id)];
        while let Some(step) = steps.pop() {
            match step {
                Step::Operator(op) => operators.push(op),
                Step::Visit(id) => match self.data(id) {
                    Data::Binary { op, left, right } if op.precedence() == precedence => {
                        steps.push(Step::Visit(*right));
                        steps.push(Step::Operator(*op));
                        steps.push(Step::Visit(*left));
                    }
                    _ => operands.push(id),
                },
            }
        }
        let mode = self.fill_mode(&operands);
        self.builder.open(self.plus(4));
        if let Some(&first) = operands.first() {
            self.scan(first);
        }
        for (op, operand) in operators.iter().zip(operands.iter().skip(1)) {
            self.builder.push_break(Break::new(mode, " ", ZERO));
            self.builder.op(op.text());
            self.builder.space();
            self.scan(*operand);
        }
        self.builder.close();
    }

    fn visit_lambda(&mut self, id: Id, params: &[Id], body: Id) {
        let parens = self.builder.peek() == "(";
        self.builder.open(if parens { self.plus(4) } else { ZERO });
        if parens {
            self.token("(");
        }
        for (at, param) in params.iter().enumerate() {
            if at > 0 {
                self.token(",");
                self.builder.break_op(" ");
            }
            if let Data::Variable(variable) = self.data(*param) {
                let direction = self.field_annotation_direction(variable.modifiers);
                self.visit_variables(&[*param], Declares::Other, direction);
            }
        }
        if parens {
            self.token(")");
        }
        self.builder.close();
        self.builder.space();
        self.builder.op("->");
        if let Some(point) = self.hug_points.remove(&id) {
            self.builder.hug_point(point);
        }
        if self.is_block(body) {
            self.builder.open(ZERO);
            self.builder.space();
            self.visit_block(body, COLLAPSED_BLOCK);
        } else {
            self.builder.open(self.plus(4));
            self.builder.break_op(" ");
            self.scan(body);
        }
        self.builder.close();
    }

    fn visit_literal(&mut self, id: Id, kind: LiteralKind) {
        let source = self.source_of(id);
        if kind == LiteralKind::TextBlock {
            self.visit_text_block(source);
        } else if let Some(digits) = source.strip_prefix('-') {
            self.token("-");
            self.token(digits.trim_matches(|c| c <= ' '));
        } else {
            self.token(source);
        }
    }

    fn visit_text_block(&mut self, source: &str) {
        let initial: Vec<&str> = lines(source)
            .map(|line| line.trim_end_matches(['\n', '\r']))
            .collect();
        let Some((first, content)) = initial.split_first() else {
            return;
        };
        let stripped = strip_indent(content);
        let Some((last, body)) = stripped.split_last() else {
            return;
        };
        let deindent = initial
            .last()
            .is_some_and(|line| line.trim_end_matches(is_java_whitespace).len() == last.len());
        if deindent {
            self.builder.break_with("", Indent::Const(-1_000_000));
        }
        let mut output = vec![first.trim_end_matches(is_java_whitespace).to_owned()];
        output.extend(body.iter().map(|line| (*line).to_owned()));
        let content = last
            .strip_suffix(TEXT_BLOCK_DELIMITER)
            .unwrap_or(last)
            .trim_end_matches(is_java_whitespace);
        if !content.is_empty() {
            output.push(format!("{content}\\"));
        }
        output.push(TEXT_BLOCK_DELIMITER.to_owned());
        self.builder.multiline_token(source, output);
    }

    fn visit_new_array(&mut self, ty: Id, dimensions: &[Id], mut dims: Dims) {
        self.builder.open(self.plus(4));
        self.token("new");
        self.builder.space();
        let extracted = self.extract_dims(ty, true);
        dims.extend(extracted.dims);
        if let Some(node) = extracted.node {
            self.scan(node);
        }
        self.builder.open(ZERO);
        let mut dimensions = dimensions.iter().copied().collect();
        self.maybe_add_dims_with(&mut dimensions, &mut dims);
        self.builder.close();
        self.builder.close();
    }

    fn visit_array_initializer(&mut self, expressions: &[Id]) {
        if expressions.is_empty() {
            self.open_brace();
            self.builder.guess_token(",");
            self.close_brace();
        } else if let Some(columns) = self.tabular_columns(expressions) {
            self.visit_tabular_initializer(expressions, columns);
        } else {
            self.visit_filled_initializer(expressions);
        }
    }

    fn visit_tabular_initializer(&mut self, expressions: &[Id], columns: usize) {
        self.builder.open(self.plus(2));
        self.token("{");
        self.builder.forced_break();
        for (at, row) in expressions.chunks(columns).enumerate() {
            if at > 0 {
                self.builder.forced_break();
            }
            let is_array = |id: &Id| matches!(self.data(*id), Data::NewArray { .. });
            let flush = columns == 1 || row.first().is_some_and(is_array);
            self.builder.open(if flush { ZERO } else { self.plus(4) });
            for (at, item) in row.iter().enumerate() {
                if at > 0 {
                    self.token(",");
                    self.builder.break_to_fill(" ");
                }
                self.scan(*item);
            }
            self.builder.guess_token(",");
            self.builder.close();
        }
        self.builder.break_with("", self.plus(-2));
        self.builder.close();
        self.close_brace();
    }

    fn visit_filled_initializer(&mut self, expressions: &[Id]) {
        let in_annotation = self
            .path
            .iter()
            .rev()
            .take(2)
            .any(|id| matches!(self.data(*id), Data::Annotation { .. }));
        let mode = self.fill_mode(expressions);
        let own_line = mode == BreakMode::Fill || !in_annotation;
        self.builder.open(self.plus(2));
        self.open_brace();
        let trailing_comma = expressions.last().is_some_and(|last| {
            let input = self.builder.input;
            input
                .token_at(self.node(*last).end)
                .is_some_and(|token| token.tok.text(input.source) == ",")
        });
        self.builder.push_break(Break::new(
            if trailing_comma {
                BreakMode::Forced
            } else {
                BreakMode::Unified
            },
            "",
            ZERO,
        ));
        if own_line {
            self.builder.open(ZERO);
        }
        for (at, expression) in expressions.iter().enumerate() {
            if at > 0 {
                self.token(",");
                self.builder.push_break(Break::new(mode, " ", ZERO));
            }
            self.scan(*expression);
        }
        self.builder.guess_token(",");
        if own_line {
            self.builder.close();
        }
        self.builder.break_with("", self.plus(-2));
        self.builder.close();
        self.close_brace();
    }
}
