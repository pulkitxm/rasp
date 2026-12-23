/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use super::{Data, Id, Visitor, ZERO};
use crate::ast::WildcardKind;
use std::collections::VecDeque;

pub(super) type Dims = VecDeque<Vec<Id>>;

#[derive(Debug)]
pub(super) struct TypeWithDims {
    pub node: Option<Id>,
    pub dims: Dims,
}

impl<'a, 's> Visitor<'a, 's> {
    pub(super) fn extract_dims(&self, ty: Id, sorted: bool) -> TypeWithDims {
        let mut dims = Dims::new();
        let mut node = ty;
        loop {
            match self.data(node) {
                Data::ArrayType { element } => node = *element,
                Data::AnnotatedType { annotations, ty }
                    if matches!(self.data(*ty), Data::ArrayType { .. }) =>
                {
                    dims.push_back(annotations.clone());
                    node = *ty;
                }
                _ => break,
            }
        }
        if sorted {
            self.rotate_to_source_order(&mut dims);
        }
        TypeWithDims {
            node: Some(node),
            dims,
        }
    }

    fn rotate_to_source_order(&self, dims: &mut Dims) {
        let mut last = None;
        for (at, dim) in dims.iter().enumerate() {
            let Some(first) = dim.first() else { continue };
            let start = self.node(*first).start;
            if let Some((last_at, last_start)) = last
                && start < last_start
            {
                let split: usize = last_at;
                dims.rotate_left(split + 1);
                return;
            }
            last = Some((at, start));
        }
    }

    pub(super) fn visit_type(&mut self, id: Id, data: &'a Data<'s>) {
        self.sync(id);
        match data {
            Data::PrimitiveType { name } => self.token(name),
            Data::ArrayType { .. } => self.visit_annotated_array_type(id),
            Data::ParameterizedType { ty, args } => self.visit_parameterized_type(*ty, args),
            Data::AnnotatedType { annotations, ty } => {
                self.visit_annotated_type(id, annotations, *ty);
            }
            Data::IntersectionType { bounds } => {
                self.builder.open(self.plus(4));
                self.bounds(bounds);
                self.builder.close();
            }
            Data::Wildcard { kind, bound } => {
                self.builder.open(ZERO);
                self.token("?");
                if let Some(bound) = bound {
                    self.builder.open(self.plus(4));
                    self.builder.space();
                    self.token(if *kind == WildcardKind::Extends {
                        "extends"
                    } else {
                        "super"
                    });
                    self.builder.break_op(" ");
                    self.scan(*bound);
                    self.builder.close();
                }
                self.builder.close();
            }
            Data::TypeParameter {
                annotations,
                name,
                bounds,
            } => {
                self.builder.open(ZERO);
                self.visit_annotations(annotations, true);
                self.token(name);
                if !bounds.is_empty() {
                    self.builder.space();
                    self.token("extends");
                    self.builder.open(self.plus(4));
                    self.builder.break_op(" ");
                    self.builder.open(self.plus(4));
                    self.bounds(bounds);
                    self.builder.close();
                    self.builder.close();
                }
                self.builder.close();
            }
            _ => {}
        }
    }

    fn bounds(&mut self, bounds: &[Id]) {
        for (at, bound) in bounds.iter().enumerate() {
            if at > 0 {
                self.builder.break_to_fill(" ");
                self.token("&");
                self.builder.space();
            }
            self.scan(*bound);
        }
    }

    fn visit_parameterized_type(&mut self, ty: Id, args: &[Id]) {
        if args.is_empty() {
            self.scan(ty);
            self.token("<");
            self.token(">");
            return;
        }
        self.builder.open(self.plus(4));
        self.scan(ty);
        self.token("<");
        self.builder.break_op("");
        self.builder.open(ZERO);
        self.separated(args, ",", " ");
        self.builder.close();
        self.builder.close();
        self.token(">");
    }

    fn visit_annotated_type(&mut self, id: Id, annotations: &[Id], ty: Id) {
        match self.data(ty) {
            Data::MemberSelect { expr, name } => {
                self.scan(*expr);
                self.token(".");
                self.visit_annotations(annotations, false);
                self.builder.break_to_fill(" ");
                self.token(name);
            }
            Data::ArrayType { .. } => self.visit_annotated_array_type(id),
            _ => {
                self.visit_annotations(annotations, false);
                self.builder.break_to_fill(" ");
                self.scan(ty);
            }
        }
    }

    fn visit_annotated_array_type(&mut self, id: Id) {
        let mut extracted = self.extract_dims(id, true);
        self.builder.open(self.plus(4));
        if let Some(node) = extracted.node {
            self.scan(node);
        }
        self.maybe_add_dims(&mut extracted.dims);
        self.builder.close();
    }

    pub(super) fn type_parameters_rest(&mut self, parameters: &[Id], indented: bool) {
        self.builder
            .open(if indented { self.plus(4) } else { ZERO });
        self.builder.break_op("");
        self.builder.open(ZERO);
        self.separated(parameters, ",", " ");
        self.token(">");
        self.builder.close();
        self.builder.close();
    }

    pub(super) fn maybe_add_dims(&mut self, annotations: &mut Dims) {
        self.maybe_add_dims_with(&mut VecDeque::new(), annotations);
    }

    pub(super) fn maybe_add_dims_with(
        &mut self,
        expressions: &mut VecDeque<Id>,
        annotations: &mut Dims,
    ) {
        let mut last_was_annotation = false;
        loop {
            match self.builder.peek() {
                "@" => {
                    let Some(dim) = annotations.pop_front() else {
                        return;
                    };
                    if dim.is_empty() {
                        continue;
                    }
                    self.builder.break_to_fill(" ");
                    self.visit_annotations(&dim, false);
                    last_was_annotation = true;
                }
                "[" => {
                    self.break_before_dim(last_was_annotation);
                    self.token("[");
                    if self.builder.peek() != "]" {
                        let Some(expression) = expressions.pop_front() else {
                            return;
                        };
                        self.scan(expression);
                    }
                    self.token("]");
                    last_was_annotation = false;
                }
                "." if self.builder.peek_at(1) == "." => {
                    self.break_before_dim(last_was_annotation);
                    self.builder.op("...");
                    last_was_annotation = false;
                }
                _ => return,
            }
            if self.builder.error.is_some() {
                return;
            }
        }
    }

    fn break_before_dim(&mut self, after_annotation: bool) {
        self.builder
            .break_to_fill(if after_annotation { " " } else { "" });
    }
}
