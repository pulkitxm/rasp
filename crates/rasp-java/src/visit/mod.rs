/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

mod arguments;
mod declarations;
mod dots;
mod expressions;
mod modifiers;
mod names;
mod statements;
mod types;

use crate::ast::{Ast, BinaryOp, Class, ClassKind, Data, Flags, Id, LiteralKind, Node, UnaryOp};
use crate::input::Input;
use crate::layout::{BlankLine, HugPoint, Indent, LayoutBuilder, ZERO};
use crate::text::span;
use crate::text::width;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Declares {
    Other,
    Field,
    Parameter,
}

#[derive(Debug, Clone, Copy)]
struct BlockStyle {
    collapse_empty: bool,
    leading_blank: bool,
    trailing_blank: bool,
}

const PLAIN_BLOCK: BlockStyle = BlockStyle {
    collapse_empty: false,
    leading_blank: false,
    trailing_blank: false,
};

const COLLAPSED_BLOCK: BlockStyle = BlockStyle {
    collapse_empty: true,
    ..PLAIN_BLOCK
};

const LOOP_BLOCK: BlockStyle = BlockStyle {
    collapse_empty: true,
    leading_blank: true,
    trailing_blank: false,
};

const MAX_ITEM_LENGTH_FOR_FILLING: i32 = 10;

const TYPE_ANNOTATIONS: [(&str, &str); 4] = [
    ("org.jspecify.annotations", "NonNull"),
    ("org.jspecify.annotations", "Nullable"),
    ("org.checkerframework.checker.nullness.qual", "NonNull"),
    ("org.checkerframework.checker.nullness.qual", "Nullable"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Kind(u8, u8);

#[expect(
    clippy::partial_pub_fields,
    reason = "the private fields keep their invariants"
)]
#[derive(Debug)]
pub(crate) struct Visitor<'a, 's> {
    ast: &'a Ast<'s>,
    pub builder: LayoutBuilder<'a, 's>,
    pub markdown_positions: Vec<u32>,
    multiplier: i32,
    in_expression: bool,
    path: Vec<Id>,
    type_annotation_names: HashSet<&'s str>,
    hug_points: HashMap<Id, HugPoint>,
    not_huggable: HashSet<Id>,
}

impl<'a, 's> Visitor<'a, 's> {
    #[must_use]
    pub(crate) fn new(ast: &'a Ast<'s>, input: &'a Input<'s>, multiplier: i32) -> Self {
        Self {
            ast,
            builder: LayoutBuilder::new(input),
            markdown_positions: Vec::new(),
            multiplier,
            in_expression: false,
            path: Vec::new(),
            type_annotation_names: HashSet::new(),
            hug_points: HashMap::new(),
            not_huggable: HashSet::new(),
        }
    }

    const fn plus(&self, columns: i32) -> Indent {
        Indent::Const(columns * self.multiplier)
    }

    fn node(&self, id: Id) -> &'a Node<'s> {
        let ast = self.ast;
        &ast[id]
    }

    fn data(&self, id: Id) -> &'a Data<'s> {
        &self.node(id).data
    }

    fn token(&mut self, token: &str) {
        self.builder.token(token);
    }

    fn open_brace(&mut self) {
        let two = self.plus(2);
        self.builder.token_with("{", ZERO, Some(two));
    }

    fn close_brace(&mut self) {
        let two = self.plus(2);
        self.builder.token_with("}", two, None);
    }

    fn sync(&mut self, id: Id) {
        let start = self.node(id).start;
        self.builder.sync(start);
    }

    fn mark(&mut self) {
        if !self.in_expression {
            self.builder.mark_for_partial_format();
        }
    }

    fn drop_empty_declarations(&mut self) {
        while self.builder.peek() == ";" {
            self.builder.forced_break();
            self.mark();
            self.token(";");
        }
    }

    fn blank_line(&mut self, wanted: BlankLine) {
        self.builder.blank_line_wanted(wanted);
    }

    fn separated(&mut self, items: &[Id], separator: &str, flat: &'static str) {
        for (at, item) in items.iter().enumerate() {
            if at > 0 {
                self.token(separator);
                self.builder.break_op(flat);
            }
            self.scan(*item);
        }
    }

    fn javadoc_position(&self, id: Id) -> Option<u32> {
        let input = self.builder.input;
        let token = input.token_at(self.node(id).start)?;
        input
            .before(token)
            .iter()
            .rfind(|tok| {
                let text = tok.text(input.source);
                text.starts_with("/**") || text.starts_with("///")
            })
            .map(|tok| tok.start)
    }

    fn record_markdown(&mut self, id: Id) {
        if let Some(at) = self.javadoc_position(id)
            && span(
                self.builder.input.source,
                at as usize,
                self.builder.input.source.len(),
            )
            .starts_with("///")
        {
            self.markdown_positions.push(at);
        }
    }

    fn length(&self, id: Id) -> i32 {
        let node = self.node(id);
        let text = span(self.builder.input.source, node.start, node.end);
        i32::try_from(width(text)).unwrap_or(i32::MAX)
    }

    fn skip_paren(&self, id: Id) -> Id {
        match self.data(id) {
            Data::Parenthesized { expr } => *expr,
            _ => id,
        }
    }

    fn is_block(&self, id: Id) -> bool {
        matches!(self.data(id), Data::Block { .. })
    }

    fn class_body(&mut self, id: Id) -> Option<&'a Class<'s>> {
        if let Data::Class(class) = self.data(id) {
            Some(class)
        } else {
            self.builder.fail("a class body is not a class".to_owned());
            None
        }
    }

    fn kind(&self, id: Id) -> Kind {
        match self.data(id) {
            Data::Identifier { .. } => Kind(1, 0),
            Data::MemberSelect { .. } => Kind(2, 0),
            Data::MethodInvocation { .. } => Kind(3, 0),
            Data::NewClass { .. } => Kind(4, 0),
            Data::NewArray { .. } => Kind(5, 0),
            Data::ArrayAccess { .. } => Kind(6, 0),
            Data::Lambda { .. } => Kind(7, 0),
            Data::MemberReference { .. } => Kind(8, 0),
            Data::Parenthesized { .. } => Kind(9, 0),
            Data::Assignment { .. } => Kind(10, 0),
            Data::CompoundAssignment { op, .. } => Kind(11, *op as u8),
            Data::Unary { op, .. } => Kind(12, *op as u8),
            Data::Binary { op, .. } => Kind(13, *op as u8),
            Data::Conditional { .. } => Kind(14, 0),
            Data::TypeCast { .. } => Kind(15, 0),
            Data::InstanceOf { .. } => Kind(16, 0),
            Data::Literal {
                kind: LiteralKind::TextBlock,
            } => Kind(17, LiteralKind::String as u8),
            Data::Literal { kind } => Kind(17, *kind as u8),
            Data::SwitchExpression { .. } => Kind(18, 0),
            Data::Annotation { .. } => Kind(19, 0),
            Data::PrimitiveType { .. } => Kind(20, 0),
            Data::ArrayType { .. } => Kind(21, 0),
            Data::ParameterizedType { .. } => Kind(22, 0),
            Data::AnnotatedType { .. } => Kind(23, 0),
            _ => Kind(0, 0),
        }
    }

    pub(crate) fn scan(&mut self, id: Id) {
        let data = self.data(id);
        if matches!(data, Data::AnyPattern) {
            self.token("_");
            return;
        }
        let was_in_expression = self.in_expression;
        self.in_expression |= is_expression(data);
        self.path.push(id);
        let depth = self.builder.depth;
        self.visit(id, data);
        self.builder.check_closed(depth);
        _ = self.path.pop();
        self.in_expression = was_in_expression;
    }

    fn visit(&mut self, id: Id, data: &'a Data<'s>) {
        match data {
            Data::CompilationUnit { .. }
            | Data::Package { .. }
            | Data::Import { .. }
            | Data::Module { .. }
            | Data::Requires { .. }
            | Data::Exports { .. }
            | Data::Opens { .. }
            | Data::Uses { .. }
            | Data::Provides { .. } => self.visit_top_level(id, data),
            Data::Class(class) => self.visit_class(id, class),
            Data::Method(method) => self.visit_method(id, method),
            Data::Variable(variable) => {
                self.sync(id);
                let direction = self.field_annotation_direction(variable.modifiers);
                self.visit_variables(&[id], Declares::Other, direction);
            }
            Data::Annotation { ty, args, .. } => self.visit_annotation(id, *ty, args),
            Data::TypeParameter { .. }
            | Data::PrimitiveType { .. }
            | Data::ArrayType { .. }
            | Data::ParameterizedType { .. }
            | Data::AnnotatedType { .. }
            | Data::IntersectionType { .. }
            | Data::Wildcard { .. } => self.visit_type(id, data),
            Data::Block { .. }
            | Data::EmptyStatement
            | Data::ExpressionStatement { .. }
            | Data::If { .. }
            | Data::While { .. }
            | Data::DoWhile { .. }
            | Data::For { .. }
            | Data::ForEach { .. }
            | Data::Labeled { .. }
            | Data::Switch { .. }
            | Data::Case { .. }
            | Data::DefaultCaseLabel
            | Data::ConstantCaseLabel { .. }
            | Data::PatternCaseLabel { .. }
            | Data::Synchronized { .. }
            | Data::Try { .. }
            | Data::Return { .. }
            | Data::Throw { .. }
            | Data::Break { .. }
            | Data::Continue { .. }
            | Data::Yield { .. }
            | Data::Assert { .. } => self.visit_statement_node(id, data),
            Data::Modifiers { .. }
            | Data::Catch { .. }
            | Data::UnionType { .. }
            | Data::AnyPattern => {}
            _ => self.visit_expression(id, data),
        }
    }
}

const fn is_expression(data: &Data<'_>) -> bool {
    matches!(
        data,
        Data::Annotation { .. }
            | Data::AnnotatedType { .. }
            | Data::ArrayAccess { .. }
            | Data::Assignment { .. }
            | Data::Binary { .. }
            | Data::CompoundAssignment { .. }
            | Data::Conditional { .. }
            | Data::Identifier { .. }
            | Data::InstanceOf { .. }
            | Data::Lambda { .. }
            | Data::Literal { .. }
            | Data::MemberReference { .. }
            | Data::MemberSelect { .. }
            | Data::MethodInvocation { .. }
            | Data::NewArray { .. }
            | Data::NewClass { .. }
            | Data::Parenthesized { .. }
            | Data::SwitchExpression { .. }
            | Data::TypeCast { .. }
            | Data::Unary { .. }
    )
}
