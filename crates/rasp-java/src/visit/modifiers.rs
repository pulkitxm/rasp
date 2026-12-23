/*! Ported from google-java-format 2.0.0 (Copyright Google Inc.), Apache License 2.0, modified: rewritten in Rust. See LICENSE-google-java-format. */

use super::{Data, Direction, Flags, Id, Visitor, ZERO};
use crate::layout::{Break, BreakMode, Tag};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy)]
enum Modifier<'s> {
    Word(&'s str),
    Annotation(Id),
}

#[derive(Debug, Default)]
pub struct SplitModifiers<'s> {
    declaration: VecDeque<Modifier<'s>>,
    type_annotations: Vec<Id>,
}

impl SplitModifiers<'_> {
    pub fn has_declaration_annotation(&self) -> bool {
        self.declaration
            .iter()
            .any(|modifier| matches!(modifier, Modifier::Annotation(_)))
    }
}

fn is_modifier(token: &str, flags: Flags) -> bool {
    match token {
        "public" => flags.contains(Flags::PUBLIC),
        "protected" => flags.contains(Flags::PROTECTED),
        "private" => flags.contains(Flags::PRIVATE),
        "abstract" => flags.contains(Flags::ABSTRACT),
        "static" => flags.contains(Flags::STATIC),
        "final" => flags.contains(Flags::FINAL),
        "transient" => flags.contains(Flags::TRANSIENT),
        "volatile" => flags.contains(Flags::VOLATILE),
        "synchronized" => flags.contains(Flags::SYNCHRONIZED),
        "native" => flags.contains(Flags::NATIVE),
        "strictfp" => flags.contains(Flags::STRICTFP),
        "default" => flags.contains(Flags::DEFAULT),
        "sealed" => flags.contains(Flags::SEALED) || flags.contains(Flags::NON_SEALED),
        "non" | "-" => flags.contains(Flags::NON_SEALED),
        _ => false,
    }
}

impl<'a, 's> Visitor<'a, 's> {
    pub(super) fn annotations_of(&self, modifiers: Id) -> &'a [Id] {
        match self.data(modifiers) {
            Data::Modifiers { annotations, .. } => annotations,
            _ => &[],
        }
    }

    pub(super) fn split_modifiers(&self, modifiers: Id, annotations: &[Id]) -> SplitModifiers<'s> {
        let flags = match self.data(modifiers) {
            Data::Modifiers { flags, .. } => *flags,
            _ => Flags::default(),
        };
        if annotations.is_empty() && !is_modifier(self.builder.peek(), flags) {
            return SplitModifiers::default();
        }
        let mut items: Vec<(u32, Modifier)> = Vec::new();
        for tok in self.builder.upcoming() {
            let after =
                annotations.partition_point(|&annotation| self.node(annotation).start <= tok.start);
            let inside = after
                .checked_sub(1)
                .and_then(|before| annotations.get(before))
                .is_some_and(|&annotation| tok.start < self.node(annotation).end);
            if inside {
                continue;
            }
            let text = tok.text(self.builder.input.source);
            if !is_modifier(text, flags) {
                break;
            }
            items.push((tok.start, Modifier::Word(text)));
        }
        items.extend(annotations.iter().map(|&annotation| {
            (
                self.node(annotation).start,
                Modifier::Annotation(annotation),
            )
        }));
        items.sort_by_key(|(start, _)| *start);
        let mut type_annotations = Vec::new();
        while let Some((_, Modifier::Annotation(annotation))) = items.last()
            && self.is_type_annotation(*annotation)
        {
            type_annotations.push(*annotation);
            items.pop();
        }
        type_annotations.reverse();
        SplitModifiers {
            declaration: items.into_iter().map(|(_, modifier)| modifier).collect(),
            type_annotations,
        }
    }

    fn is_type_annotation(&self, annotation: Id) -> bool {
        if let Data::Annotation { ty, .. } = self.data(annotation)
            && let Data::Identifier { name } = self.data(*ty)
        {
            self.type_annotation_names.contains(name)
        } else {
            false
        }
    }

    pub(super) fn visit_modifiers(
        &mut self,
        split: SplitModifiers<'s>,
        direction: Direction,
        tag: Option<Tag>,
    ) -> Vec<Id> {
        let SplitModifiers {
            mut declaration,
            type_annotations,
        } = split;
        if declaration.is_empty() {
            return type_annotations;
        }
        let mut trailing = match direction {
            Direction::Vertical => Break::forced(ZERO),
            Direction::Horizontal => Break::new(BreakMode::Unified, " ", ZERO),
        };
        trailing.tag = tag;
        self.builder.open(ZERO);
        let mut annotated = false;
        while let Some(Modifier::Annotation(annotation)) = declaration.front().copied() {
            if annotated {
                self.builder.push_break(trailing);
            }
            self.scan(annotation);
            declaration.pop_front();
            annotated = true;
        }
        self.builder.close();
        if annotated {
            self.builder.push_break(trailing);
        }
        if declaration.is_empty() {
            return type_annotations;
        }
        self.builder.open(ZERO);
        let mut first = true;
        while let Some(modifier) = declaration.pop_front() {
            if !first {
                self.break_fill();
            }
            first = false;
            match modifier {
                Modifier::Annotation(annotation) => self.scan(annotation),
                Modifier::Word(word) => {
                    self.token(word);
                    let suffix = if word == "non" { 2 } else { 0 };
                    for modifier in declaration.drain(..suffix.min(declaration.len())) {
                        if let Modifier::Word(word) = modifier {
                            self.token(word);
                        }
                    }
                }
            }
        }
        self.builder.close();
        self.break_fill();
        type_annotations
    }

    fn break_fill(&mut self) {
        self.builder.open(ZERO);
        self.builder.break_to_fill(" ");
        self.builder.close();
    }

    pub(super) fn visit_annotations(&mut self, annotations: &[Id], break_after: bool) {
        if annotations.is_empty() {
            return;
        }
        for (at, annotation) in annotations.iter().enumerate() {
            if at > 0 {
                self.builder.break_to_fill(" ");
            }
            self.scan(*annotation);
        }
        if break_after {
            self.builder.break_to_fill(" ");
        }
    }

    pub(super) fn vertical_annotations(&mut self, annotations: &[Id]) {
        for annotation in annotations {
            self.builder.forced_break();
            self.scan(*annotation);
            self.builder.forced_break();
        }
    }

    pub(super) fn type_declaration_modifiers(&mut self, modifiers: Id) {
        let split = self.split_modifiers(modifiers, self.annotations_of(modifiers));
        let type_annotations = self.visit_modifiers(split, Direction::Vertical, None);
        self.vertical_annotations(&type_annotations);
    }

    pub(super) fn visit_and_break_modifiers(&mut self, modifiers: Id, direction: Direction) {
        let split = self.split_modifiers(modifiers, self.annotations_of(modifiers));
        let type_annotations = self.visit_modifiers(split, direction, None);
        self.visit_annotations(&type_annotations, true);
    }

    fn has_arguments(&self, annotation: Id) -> bool {
        matches!(self.data(annotation), Data::Annotation { args, .. } if !args.is_empty())
    }

    pub(super) fn field_annotation_direction(&self, modifiers: Id) -> Direction {
        if self
            .annotations_of(modifiers)
            .iter()
            .any(|annotation| self.has_arguments(*annotation))
        {
            Direction::Vertical
        } else {
            Direction::Horizontal
        }
    }

    pub(super) fn local_annotation_direction(&self, modifiers: Id) -> Direction {
        match self.annotations_of(modifiers) {
            [] => Direction::Horizontal,
            [annotation] if !self.has_arguments(*annotation) => Direction::Horizontal,
            _ => Direction::Vertical,
        }
    }

    pub(super) fn visit_annotation(&mut self, id: Id, ty: Id, args: &[Id]) {
        self.sync(id);
        let is_assignment =
            |visitor: &Self, arg: Id| matches!(visitor.data(arg), Data::Assignment { .. });
        if let [value] = args
            && !is_assignment(self, *value)
        {
            let array = matches!(self.data(*value), Data::NewArray { .. });
            self.builder.open(if array { ZERO } else { self.plus(4) });
            self.token("@");
            self.scan(ty);
            self.token("(");
            if !array {
                self.builder.break_op("");
            }
            self.scan(*value);
            self.builder.close();
            self.token(")");
            return;
        }
        self.builder.open(ZERO);
        self.token("@");
        self.scan(ty);
        if args.is_empty() {
            if self.builder.peek() == "(" {
                self.token("(");
                self.token(")");
            }
            self.builder.close();
            return;
        }
        self.builder.open(self.plus(4));
        self.token("(");
        self.builder.break_op("");
        let has_array = args.iter().any(|arg| self.is_array_value(*arg));
        for (at, arg) in args.iter().enumerate() {
            if at > 0 {
                self.token(",");
                if has_array {
                    self.builder.forced_break();
                } else {
                    self.builder.break_op(" ");
                }
            }
            if let Data::Assignment { target, value } = self.data(*arg) {
                self.annotation_argument(*arg, *target, *value);
            } else {
                self.scan(*arg);
            }
        }
        self.token(")");
        self.builder.close();
        self.builder.close();
    }

    fn is_array_value(&self, arg: Id) -> bool {
        if let Data::Assignment { value, .. } = self.data(arg) {
            matches!(self.data(*value), Data::NewArray { ty: None, .. })
        } else {
            false
        }
    }

    fn annotation_argument(&mut self, id: Id, target: Id, value: Id) {
        let array = matches!(self.data(value), Data::NewArray { .. });
        self.sync(id);
        self.builder.open(if array { ZERO } else { self.plus(4) });
        self.scan(target);
        self.builder.space();
        self.token("=");
        if array {
            self.builder.space();
        } else {
            self.builder.break_op(" ");
        }
        self.scan(value);
        self.builder.close();
    }
}
