use super::kinds::{after_first_angle, is_built_in, is_closer, is_identifier, is_pseudo, is_word};
use super::{MOST_NESTING, Parser};
use crate::token::{TokenId, TokenKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) token: TokenId,
    closed: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TypeBase {
    Missing,
    Void,
    Named,
    Record,
    Bare,
}

#[derive(Clone, Copy)]
pub(super) struct TypeShape {
    pub(super) base: TypeBase,
    pub(super) end: Place,
    pub(super) question: Option<Place>,
    pub(super) functions: u32,
    pub(super) type_arguments: bool,
    pub(super) recovered: bool,
}

impl TypeShape {
    fn new(base: TypeBase, end: Place) -> Self {
        Self {
            base,
            end,
            question: None,
            functions: 0,
            type_arguments: false,
            recovered: false,
        }
    }

    pub(super) fn is_missing(&self) -> bool {
        self.base == TypeBase::Missing
    }

    pub(super) fn exists(&self) -> bool {
        self.base != TypeBase::Missing
    }

    pub(super) fn could_be_expression(&self) -> bool {
        matches!(self.base, TypeBase::Named | TypeBase::Record)
            && self.functions == 0
            && !self.type_arguments
    }

    pub(super) fn without_question(mut self) -> Self {
        if let Some(question) = self.question.take() {
            self.end = question;
        }
        self
    }
}

#[derive(Clone, Copy)]
pub(super) struct AngleShape {
    pub(super) end: Place,
    pub(super) recovered: bool,
    pub(super) closed: bool,
    simple: bool,
}

pub(super) const fn place(token: TokenId) -> Place {
    Place { token, closed: 0 }
}

impl Parser {
    pub(super) fn here(&self) -> Place {
        place(self.cursor)
    }

    pub(super) fn kind_at(&self, place: Place) -> TokenKind {
        let mut kind = self.kind_of(place.token);
        for _ in 0..place.closed {
            kind = after_first_angle(kind);
        }
        kind
    }

    pub(super) fn past(&self, at: Place) -> Place {
        place(self.next_of(at.token))
    }

    fn past_group(&self, at: Place) -> Place {
        place(self.after_group(at.token))
    }

    fn past_angle(&self, at: Place) -> Option<Place> {
        match self.kind_at(at) {
            TokenKind::Gt => Some(self.past(at)),
            kind if is_closer(kind) => Some(Place {
                token: at.token,
                closed: at.closed + 1,
            }),
            _ => None,
        }
    }

    pub(super) fn is_function_type(&self, at: Place) -> bool {
        self.kind_at(at) == TokenKind::KwFunction
            && matches!(
                self.kind_of(self.next_of(at.token)),
                TokenKind::Lt | TokenKind::OpenParen
            )
    }

    fn is_type_reference(&self, at: Place) -> bool {
        let kind = self.kind_at(at);
        kind == TokenKind::Identifier
            || is_pseudo(kind)
            || matches!(
                kind,
                TokenKind::KwDynamic | TokenKind::KwFunction | TokenKind::KwVoid
            )
            || (is_built_in(kind) && self.kind_at(self.past(at)) == TokenKind::Period)
    }

    pub(super) fn looks_like_name(&self, at: Place) -> bool {
        let kind = self.kind_at(at);
        matches!(kind, TokenKind::KwThis | TokenKind::KwSuper)
            || (is_identifier(kind)
                && (kind != TokenKind::KwTypedef || !is_identifier(self.kind_at(self.past(at)))))
    }

    pub(super) fn type_here(&self, required: bool) -> TypeShape {
        self.type_at(self.here(), required)
    }

    pub(super) fn declared_type_here(&self) -> TypeShape {
        self.type_in(self.here(), false, true)
    }

    pub(super) fn type_at(&self, start: Place, required: bool) -> TypeShape {
        self.type_in(start, required, false)
    }

    fn type_in(&self, start: Place, required: bool, declaring: bool) -> TypeShape {
        if self.is_late() {
            return TypeShape::new(TypeBase::Missing, start);
        }
        let depth = self.lookahead_depth.get();
        if depth >= MOST_NESTING {
            self.too_deep.set(true);
        }
        if self.too_deep.get() {
            return TypeShape::new(TypeBase::Missing, start);
        }
        let key = (
            start.token.index() as u32,
            start.closed * 4 + u8::from(required) * 2 + u8::from(declaring),
        );
        if let Some(known) = self.types.borrow().get(&key) {
            return *known;
        }
        let steps = self.steps.get();
        self.lookahead_depth.set(depth + 1);
        let shape = self.shape_of_type(start, required, declaring);
        self.lookahead_depth.set(depth);
        if self.steps.get() != steps && start.token.index() < self.scanned_tokens {
            _ = self.types.borrow_mut().insert(key, shape);
        }
        shape
    }

    fn shape_of_type(&self, start: Place, required: bool, declaring: bool) -> TypeShape {
        let missing = TypeShape::new(TypeBase::Missing, start);
        let kind = self.kind_at(start);
        if kind == TokenKind::OpenParen {
            return self.record_shape(start, required);
        }
        if !self.is_type_reference(start) {
            return self.built_in_shape(start, required, declaring);
        }
        let next = self.past(start);
        if kind == TokenKind::KwVoid {
            return self.void_shape(next, required);
        }
        if self.is_function_type(start) {
            let mut shape = TypeShape::new(TypeBase::Bare, start);
            self.rest(&mut shape, required);
            if shape.functions > 0 {
                return shape;
            }
            shape.base = TypeBase::Named;
            shape.end = next;
            return if required { shape } else { missing };
        }
        if let Some(angles) = self.angles(next, declaring) {
            return self.generic_shape(start, angles, required);
        }
        if self.kind_at(next) == TokenKind::Period {
            return self.prefixed_shape(start, required, declaring);
        }
        let mut shape = TypeShape::new(TypeBase::Named, next);
        self.rest(&mut shape, required);
        if shape.functions > 0 {
            return shape;
        }
        if self.is_function_type(shape.end) {
            return shape;
        }
        if required || self.looks_like_name(shape.end) {
            shape
        } else {
            missing
        }
    }

    fn built_in_shape(&self, start: Place, required: bool, declaring: bool) -> TypeShape {
        let missing = TypeShape::new(TypeBase::Missing, start);
        let kind = self.kind_at(start);
        if !is_built_in(kind) {
            return missing;
        }
        let next = self.past(start);
        let angles = self.angles(next, declaring);
        let accepted = match angles {
            Some(angles) => required || self.looks_like_name(angles.end),
            None => {
                (required || self.is_function_type(next))
                    && !matches!(
                        kind,
                        TokenKind::KwGet
                            | TokenKind::KwSet
                            | TokenKind::KwFactory
                            | TokenKind::KwOperator
                    )
                    && (kind != TokenKind::KwTypedef || !is_identifier(self.kind_at(next)))
            }
        };
        if !accepted {
            return missing;
        }
        let mut shape = TypeShape::new(TypeBase::Named, angles.map_or(next, |angles| angles.end));
        shape.type_arguments = angles.is_some();
        shape.recovered = true;
        self.rest(&mut shape, required);
        shape
    }

    fn void_shape(&self, next: Place, required: bool) -> TypeShape {
        let mut shape = TypeShape::new(TypeBase::Void, next);
        if self.is_function_type(next) {
            self.rest(&mut shape, required);
        } else if let Some(angles) = self.angles(next, false) {
            shape.end = angles.end;
        }
        shape
    }

    fn generic_shape(&self, start: Place, angles: AngleShape, required: bool) -> TypeShape {
        let mut shape = TypeShape::new(TypeBase::Named, angles.end);
        shape.type_arguments = true;
        shape.recovered = angles.recovered;
        self.rest(&mut shape, required);
        let ended = !angles.simple
            && matches!(
                self.kind_at(shape.end),
                TokenKind::Eof | TokenKind::CloseBrace
            );
        if required || shape.functions > 0 || ended || self.looks_like_name(shape.end) {
            shape
        } else {
            TypeShape::new(TypeBase::Missing, start)
        }
    }

    fn prefixed_shape(&self, start: Place, required: bool, declaring: bool) -> TypeShape {
        let missing = TypeShape::new(TypeBase::Missing, start);
        let name = self.past(self.past(start));
        if !self.is_type_reference(name) && !(required && is_word(self.kind_at(name))) {
            return missing;
        }
        let angles = self.angles(self.past(name), declaring);
        let end = angles.map_or(self.past(name), |angles| angles.end);
        let mut shape = TypeShape::new(TypeBase::Named, end);
        shape.type_arguments = angles.is_some();
        shape.recovered = angles.is_some_and(|angles| angles.recovered);
        self.rest(&mut shape, required);
        if required || shape.functions > 0 || self.looks_like_name(shape.end) {
            shape
        } else {
            missing
        }
    }

    fn rest(&self, shape: &mut TypeShape, required: bool) {
        if self.kind_at(shape.end) == TokenKind::Question {
            shape.question = Some(shape.end);
            shape.end = self.past(shape.end);
        }
        while self.kind_at(shape.end) == TokenKind::KwFunction {
            let after_name = self.past(shape.end);
            let open = self
                .angles(after_name, true)
                .map_or(after_name, |angles| angles.end);
            if self.kind_at(open) != TokenKind::OpenParen {
                break;
            }
            let end = self.past_group(open);
            let nullable = self.kind_at(end) == TokenKind::Question;
            let after = if nullable { self.past(end) } else { end };
            let next = self.kind_at(after);
            if !required
                && !is_identifier(next)
                && !matches!(next, TokenKind::KwThis | TokenKind::KwSuper)
            {
                break;
            }
            shape.functions += 1;
            shape.question = nullable.then_some(end);
            shape.end = after;
        }
    }

    fn record_shape(&self, start: Place, required: bool) -> TypeShape {
        let end = self.past_group(start);
        let mut shape = TypeShape::new(TypeBase::Record, end);
        let nullable = self.kind_at(end) == TokenKind::Question;
        let after = if nullable { self.past(end) } else { end };
        if self.is_function_type(after) {
            self.rest(&mut shape, required);
            if shape.functions > 0 {
                return shape;
            }
        }
        shape.question = nullable.then_some(end);
        shape.end = after;
        shape.recovered = !self.is_record_type(start);
        if required || self.may_follow_record_type(after, shape.recovered) {
            shape
        } else {
            TypeShape::new(TypeBase::Missing, start)
        }
    }

    fn may_follow_record_type(&self, after: Place, recovered: bool) -> bool {
        use TokenKind as T;
        let mut next = after;
        let accessor = matches!(self.kind_at(next), T::KwGet | T::KwSet)
            && is_identifier(self.kind_at(self.past(next)));
        if accessor {
            next = self.past(next);
        }
        let kind = self.kind_at(next);
        let following = self.kind_at(self.past(next));
        if is_identifier(kind) {
            return matches!(
                following,
                T::Semicolon
                    | T::Eq
                    | T::Lt
                    | T::OpenParen
                    | T::Comma
                    | T::CloseParen
                    | T::KwIn
                    | T::CloseBrace
                    | T::Colon
                    | T::CloseBracket
                    | T::Eof
            ) || (accessor
                && matches!(following, T::Arrow | T::OpenBrace | T::KwAsync | T::KwSync))
                || (kind == T::KwOperator && super::kinds::is_definable_operator(following));
        }
        if matches!(kind, T::KwThis | T::KwSuper) && following == T::Period {
            return true;
        }
        !recovered
            && matches!(
                kind,
                T::Comma | T::Gt | T::GtGt | T::GtGtEq | T::GtGtGt | T::GtGtGtEq | T::Eof
            )
    }

    fn is_record_type(&self, open: Place) -> bool {
        let close = place(self.group_end(open.token));
        let mut at = self.past(open);
        let mut fields = 0;
        let mut named = false;
        let mut comma = false;
        loop {
            match self.kind_at(at) {
                TokenKind::CloseParen => break,
                TokenKind::CloseBrace if named => {
                    at = self.past(at);
                    break;
                }
                TokenKind::OpenBrace if !named => {
                    named = true;
                    at = self.past(at);
                }
                _ => {}
            }
            fields += 1;
            if self.kind_at(at) == TokenKind::At {
                at = self.past_metadata(at);
            }
            let ty = self.type_at(at, true);
            if ty.recovered {
                return false;
            }
            at = ty.end;
            if is_identifier(self.kind_at(at)) {
                at = self.past(at);
            } else if named {
                return false;
            }
            match self.kind_at(at) {
                TokenKind::Comma => {
                    comma = true;
                    at = self.past(at);
                }
                TokenKind::CloseParen => break,
                TokenKind::CloseBrace if self.kind_at(self.past(at)) == TokenKind::CloseParen => {
                    at = self.past(at);
                    break;
                }
                _ => return false,
            }
        }
        at == close && (fields != 1 || named || comma)
    }

    fn past_metadata(&self, at: Place) -> Place {
        let mut at = self.past(at);
        if !is_identifier(self.kind_at(at)) {
            return at;
        }
        at = self.past(at);
        at = self.past_dotted(at);
        if let Some(angles) = self.angles(at, false) {
            at = angles.end;
        }
        at = self.past_dotted(at);
        if self.kind_at(at) == TokenKind::OpenParen {
            at = self.past_group(at);
        }
        at
    }

    fn past_dotted(&self, at: Place) -> Place {
        if self.kind_at(at) != TokenKind::Period {
            return at;
        }
        let name = self.past(at);
        if is_identifier(self.kind_at(name)) {
            self.past(name)
        } else {
            name
        }
    }

    pub(super) fn type_arguments_at(&self, at: Place) -> Option<AngleShape> {
        self.angles(at, false)
    }

    pub(super) fn type_parameters_at(&self, at: Place) -> Option<AngleShape> {
        self.angles(at, true)
    }

    pub(super) fn past_type_parameters(&self, at: Place) -> Place {
        self.type_parameters_at(at).map_or(at, |angles| angles.end)
    }

    pub(super) fn method_type_arguments_at(&self, at: Place) -> Option<AngleShape> {
        use TokenKind as T;
        let angles = self.type_arguments_at(at)?;
        let follows = matches!(
            self.kind_at(angles.end),
            T::OpenParen
                | T::Period
                | T::EqEq
                | T::BangEq
                | T::CloseParen
                | T::CloseBracket
                | T::CloseBrace
                | T::Semicolon
                | T::Colon
                | T::Comma
                | T::Eof
        );
        (follows && !angles.recovered).then_some(angles)
    }

    fn angles(&self, open: Place, declaring: bool) -> Option<AngleShape> {
        if self.kind_at(open) != TokenKind::Lt {
            return None;
        }
        let key = (open.token.index() as u32, u8::from(declaring));
        if let Some(known) = self.arguments.borrow().get(&key) {
            return *known;
        }
        let steps = self.steps.get();
        let shape = self.shape_of_angles(open, declaring);
        if self.steps.get() != steps && open.token.index() < self.scanned_tokens {
            _ = self.arguments.borrow_mut().insert(key, shape);
        }
        shape
    }

    fn shape_of_angles(&self, open: Place, declaring: bool) -> Option<AngleShape> {
        let first = self.past(open);
        let kind = self.kind_at(first);
        if kind == TokenKind::Identifier || is_pseudo(kind) {
            let closer = self.past(first);
            if matches!(
                self.kind_at(closer),
                TokenKind::Gt | TokenKind::GtGt | TokenKind::GtEq
            ) {
                return self.past_angle(closer).map(|end| AngleShape {
                    end,
                    recovered: false,
                    closed: true,
                    simple: true,
                });
            }
        } else if kind == TokenKind::OpenParen {
            let ty = self.type_at(first, false);
            if ty.base != TypeBase::Record || ty.recovered {
                return None;
            }
        }
        self.angle_list(first, declaring)
    }

    fn angle_list(&self, first: Place, declaring: bool) -> Option<AngleShape> {
        let mut at = first;
        let mut recovered = false;
        loop {
            let mut ty = self.type_in(at, true, declaring);
            recovered |= ty.recovered;
            let mut start = at;
            while ty.is_missing() && self.kind_at(start) == TokenKind::At {
                start = self.past_metadata(start);
                ty = self.type_in(start, true, declaring);
            }
            if ty.is_missing() {
                let kind = self.kind_at(start);
                if start == first && !declaring && !is_closer(kind) && kind != TokenKind::Comma {
                    return None;
                }
                if kind != TokenKind::Comma {
                    return Some(self.recovered_angles(start));
                }
            }
            let mut end = ty.end;
            if self.kind_at(end) == TokenKind::KwExtends {
                end = self.type_in(self.past(end), true, declaring).end;
            }
            if self.kind_at(end) == TokenKind::Comma {
                at = self.past(end);
                continue;
            }
            if let Some(end) = self.past_angle(end) {
                return Some(AngleShape {
                    end,
                    recovered,
                    closed: true,
                    simple: false,
                });
            }
            if !declaring {
                return None;
            }
            return Some(self.recovered_angles(end));
        }
    }

    fn recovered_angles(&self, at: Place) -> AngleShape {
        let after = if self.kind_at(at) == TokenKind::OpenParen {
            self.past_group(at)
        } else {
            at
        };
        let end = self.past_angle(after);
        AngleShape {
            end: end.unwrap_or(after),
            recovered: true,
            closed: end.is_some(),
            simple: false,
        }
    }
}
