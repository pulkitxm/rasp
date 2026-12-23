use super::tag::Tag;
use super::{Parse, Parser};
use crate::ast::{Data, Id, WildcardKind};
use crate::token::Keyword;

const RESTRICTED: [&str; 5] = ["var", "yield", "record", "sealed", "permits"];

impl<'s> Parser<'s, '_> {
    pub(super) fn is_restricted(&self, at: usize) -> bool {
        self.tag_at(at) == Tag::Identifier && RESTRICTED.contains(&self.text_at(at))
    }

    pub(super) fn refuse_restricted(&mut self, at: usize) -> Parse<()> {
        if self.is_restricted(at) {
            let message = format!("'{}' is not allowed here", self.text_at(at));
            return self.fail_at(self.tok(at).start, &message);
        }
        Ok(())
    }

    pub(super) fn type_name(&mut self) -> Parse<&'s str> {
        self.refuse_restricted(self.at)?;
        self.identifier()
    }

    pub(super) fn annotations(&mut self, type_annotation: bool) -> Parse<Vec<Id>> {
        let mut annotations = Vec::new();
        while self.tag() == Tag::At && self.peek(1) != Tag::Key(Keyword::Interface) {
            annotations.push(self.annotation(type_annotation)?);
        }
        Ok(annotations)
    }

    pub(super) fn primitive(&mut self) -> Id {
        let start = self.start();
        let name = self.text();
        self.advance();
        self.node(start, Data::PrimitiveType { name })
    }

    pub(super) fn ident(&mut self) -> Parse<Id> {
        let start = self.start();
        let name = self.identifier()?;
        Ok(self.node(start, Data::Identifier { name }))
    }

    pub(super) fn qualified_name(&mut self) -> Parse<Id> {
        let mut name = self.ident()?;
        while self.tag() == Tag::Dot {
            self.advance();
            name = self.select_name(name)?;
        }
        Ok(name)
    }

    pub(super) fn select_name(&mut self, expr: Id) -> Parse<Id> {
        let name = self.identifier()?;
        let start = self.start_of(expr);
        Ok(self.node(start, Data::MemberSelect { expr, name }))
    }

    pub(super) fn annotated(&mut self, annotations: Vec<Id>, ty: Id) -> Id {
        if annotations.is_empty() {
            return ty;
        }
        let first = annotations
            .first()
            .map_or(u32::MAX, |&id| self.start_of(id));
        let start = first.min(self.start_of(ty));
        let end = self.ast[ty].end;
        self.ast
            .push(start, end, Data::AnnotatedType { annotations, ty })
    }

    pub(super) fn parse_type(&mut self) -> Parse<Id> {
        let annotations = self.annotations(true)?;
        self.type_after_annotations(annotations)
    }

    pub(super) fn type_after_annotations(&mut self, annotations: Vec<Id>) -> Parse<Id> {
        if self.tag() == Tag::Key(Keyword::Void) {
            let ty = self.primitive();
            return Ok(self.annotated(annotations, ty));
        }
        let ty = self.element_type(annotations)?;
        self.dimensions(ty)
    }

    fn element_type(&mut self, annotations: Vec<Id>) -> Parse<Id> {
        if self.tag().is_primitive() {
            let ty = self.primitive();
            return Ok(self.annotated(annotations, ty));
        }
        if self.tag() != Tag::Identifier {
            let message = format!("expected a type, found {}", self.found());
            return self.fail(&message);
        }
        if !matches!(self.peek(1), Tag::Dot | Tag::LESS) {
            self.refuse_restricted(self.at)?;
        }
        let name = self.ident()?;
        let name = self.annotated(annotations, name);
        self.type_rest(name)
    }

    pub(super) fn type_rest(&mut self, base: Id) -> Parse<Id> {
        let mut ty = base;
        loop {
            match self.tag() {
                Tag::LESS => {
                    let args = self.type_arguments()?;
                    let start = self.start_of(ty);
                    ty = self.node(start, Data::ParameterizedType { ty, args });
                    if self.tag() != Tag::Dot {
                        return Ok(ty);
                    }
                }
                Tag::Dot => {
                    self.advance();
                    let annotations = self.annotations(true)?;
                    let selected = self.select_name(ty)?;
                    ty = self.annotated(annotations, selected);
                }
                _ => return Ok(ty),
            }
        }
    }

    pub(super) fn dimensions(&mut self, element: Id) -> Parse<Id> {
        let mut dimensions = Vec::new();
        while self.starts_dimension() {
            dimensions.push(self.annotations(true)?);
            self.expect(Tag::LeftBracket)?;
            self.expect(Tag::RightBracket)?;
        }
        Ok(self.wrap_dimensions(element, dimensions))
    }

    pub(super) fn starts_dimension(&self) -> bool {
        match self.tag() {
            Tag::LeftBracket => self.peek(1) == Tag::RightBracket,
            Tag::At => self.skip_annotations(self.at).is_some_and(|at| {
                self.tag_at(at) == Tag::LeftBracket && self.tag_at(at + 1) == Tag::RightBracket
            }),
            _ => false,
        }
    }

    pub(super) fn wrap_dimensions(&mut self, element: Id, dimensions: Vec<Vec<Id>>) -> Id {
        let start = self.start_of(element);
        let mut ty = element;
        for annotations in dimensions.into_iter().rev() {
            ty = self.node(start, Data::ArrayType { element: ty });
            ty = self.annotated(annotations, ty);
        }
        ty
    }

    pub(super) fn close_angle(&mut self) -> Parse<()> {
        let rest = match self.tag() {
            Tag::GREATER => {
                self.advance();
                return Ok(());
            }
            Tag::SHIFT_RIGHT => Tag::GREATER,
            Tag::UNSIGNED_SHIFT_RIGHT => Tag::SHIFT_RIGHT,
            _ => {
                let message = format!("expected '>', found {}", self.found());
                return self.fail(&message);
            }
        };
        if let Some(tok) = self.toks.get_mut(self.at) {
            tok.tag = rest;
            tok.start += 1;
            self.previous_end = tok.start;
        }
        Ok(())
    }

    pub(super) fn type_arguments(&mut self) -> Parse<Vec<Id>> {
        self.expect(Tag::LESS)?;
        let mut args = Vec::new();
        loop {
            args.push(self.nested(Self::type_argument)?);
            if !self.eat(Tag::Comma) {
                break;
            }
        }
        self.close_angle()?;
        Ok(args)
    }

    pub(super) fn explicit_type_arguments(&mut self) -> Parse<Vec<Id>> {
        if self.tag() != Tag::LESS {
            return Ok(Vec::new());
        }
        let args = self.type_arguments()?;
        let wildcard = args.iter().find(|&&id| match &self.ast[id].data {
            Data::Wildcard { .. } => true,
            Data::AnnotatedType { ty, .. } => {
                matches!(self.ast[*ty].data, Data::Wildcard { .. })
            }
            _ => false,
        });
        match wildcard {
            Some(&id) => self.fail_at(self.start_of(id), "wildcards are not allowed here"),
            None => Ok(args),
        }
    }

    fn type_argument(&mut self) -> Parse<Id> {
        let annotations = self.annotations(true)?;
        if self.tag() != Tag::Question {
            return self.type_after_annotations(annotations);
        }
        let start = self.start();
        self.advance();
        let kind = match self.tag() {
            Tag::Key(Keyword::Extends) => WildcardKind::Extends,
            Tag::Key(Keyword::Super) => WildcardKind::Super,
            _ => WildcardKind::Unbounded,
        };
        let bound = if kind == WildcardKind::Unbounded {
            None
        } else {
            self.advance();
            Some(self.parse_type()?)
        };
        let wildcard = self.node(start, Data::Wildcard { kind, bound });
        Ok(self.annotated(annotations, wildcard))
    }

    pub(super) fn type_parameters(&mut self) -> Parse<Vec<Id>> {
        let mut parameters = Vec::new();
        if self.tag() != Tag::LESS {
            return Ok(parameters);
        }
        self.advance();
        loop {
            let start = self.start();
            let annotations = self.annotations(true)?;
            let name = self.type_name()?;
            let mut bounds = Vec::new();
            if self.eat(Tag::Key(Keyword::Extends)) {
                bounds.push(self.parse_type()?);
                while self.eat(Tag::AND) {
                    bounds.push(self.parse_type()?);
                }
            }
            parameters.push(self.node(
                start,
                Data::TypeParameter {
                    annotations,
                    name,
                    bounds,
                },
            ));
            if !self.eat(Tag::Comma) {
                break;
            }
        }
        self.close_angle()?;
        Ok(parameters)
    }

    pub(super) fn type_list(&mut self) -> Parse<Vec<Id>> {
        let mut types = vec![self.parse_type()?];
        while self.eat(Tag::Comma) {
            types.push(self.parse_type()?);
        }
        Ok(types)
    }
}
