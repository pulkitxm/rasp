use super::Parser;
use super::expressions::Constant;
use super::kinds::{EQUALITY, is_identifier};
use super::lookahead::{Place, TypeBase, TypeShape};
use crate::Result;
use crate::ast::{
    AssignedVariablePattern, CastPattern, ConstantPattern, DeclaredVariablePattern, GuardedPattern,
    ImportPrefixReference, ListPattern, LogicalAndPattern, LogicalOrPattern, MapPattern,
    MapPatternEntry, NamedType, NodeId, NullAssertPattern, NullCheckPattern, ObjectPattern,
    ParenthesizedPattern, PatternAssignment, PatternField, PatternFieldName, RecordPattern,
    RelationalPattern, RestPatternElement, WhenClause, WildcardPattern,
};
use crate::token::{TokenId, TokenKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PatternUse {
    Declaration,
    Matching,
    Assignment,
}

#[derive(Clone, Copy)]
struct Primary {
    pattern: NodeId,
    unary_allowed: bool,
}

fn starts_pattern(kind: TokenKind) -> bool {
    use TokenKind as T;
    is_identifier(kind)
        || matches!(
            kind,
            T::Integer
                | T::Hexadecimal
                | T::Double
                | T::String
                | T::Hash
                | T::KwNull
                | T::KwTrue
                | T::KwFalse
                | T::OpenBrace
                | T::OpenParen
                | T::OpenBracket
                | T::Index
                | T::Lt
                | T::LtEq
                | T::Gt
                | T::GtEq
                | T::BangEq
                | T::EqEq
                | T::KwVar
                | T::KwFinal
                | T::KwConst
        )
}

impl Parser {
    pub(super) fn looks_like_outer_pattern_equals(&self, start: Place) -> bool {
        self.outer_pattern_end(start)
            .is_some_and(|end| self.kind_after(end) == TokenKind::Eq)
    }

    pub(super) fn outer_pattern_end(&self, start: Place) -> Option<TokenId> {
        let mut at = start;
        if is_identifier(self.kind_at(at)) {
            at = self.past(at);
            if self.kind_at(at) == TokenKind::Period {
                at = self.past(at);
                if !is_identifier(self.kind_at(at)) {
                    return None;
                }
                at = self.past(at);
            }
            if let Some(angles) = self.type_arguments_at(at) {
                at = angles.end;
            }
            return (self.kind_at(at) == TokenKind::OpenParen).then(|| self.group_end(at.token));
        }
        let angles = self.type_arguments_at(at);
        if let Some(angles) = angles {
            at = angles.end;
        }
        match self.kind_at(at) {
            TokenKind::Index => Some(at.token),
            TokenKind::OpenBracket | TokenKind::OpenBrace => Some(self.group_end(at.token)),
            TokenKind::OpenParen if angles.is_none() => Some(self.group_end(at.token)),
            _ => None,
        }
    }

    pub(super) fn pattern_assignment(&mut self, cascades: bool) -> Result<NodeId> {
        let pattern = self.pattern(PatternUse::Assignment)?;
        let equals = self.expect(TokenKind::Eq)?;
        let expression = if cascades {
            self.expression()?
        } else {
            self.expression_without_cascade()?
        };
        Ok(self.add(PatternAssignment {
            pattern,
            equals,
            expression,
        }))
    }

    pub(super) fn guarded_pattern(&mut self) -> Result<NodeId> {
        let pattern = self.pattern(PatternUse::Matching)?;
        let when_clause = match self.eat(TokenKind::KwWhen) {
            Some(when_keyword) => {
                let expression = self.expression()?;
                Some(self.add(WhenClause {
                    when_keyword,
                    expression,
                }))
            }
            None => None,
        };
        Ok(self.add(GuardedPattern {
            pattern,
            when_clause,
        }))
    }

    pub(super) fn pattern(&mut self, usage: PatternUse) -> Result<NodeId> {
        self.pattern_above(usage, 1).map(|primary| primary.pattern)
    }

    fn pattern_level(&self) -> u8 {
        match self.kind() {
            TokenKind::BarBar => 1,
            TokenKind::AmpAmp => 2,
            TokenKind::KwAs | TokenKind::Bang | TokenKind::Question => 3,
            _ => 0,
        }
    }

    fn pattern_above(&mut self, usage: PatternUse, least: u8) -> Result<Primary> {
        self.nested(|parser| {
            let mut left = parser.primary_pattern(usage)?;
            loop {
                let level = parser.pattern_level();
                if level < least || level == 0 {
                    return Ok(left);
                }
                left = Primary {
                    pattern: parser.pattern_operator(usage, left, level)?,
                    unary_allowed: false,
                };
            }
        })
    }

    fn pattern_operator(&mut self, usage: PatternUse, left: Primary, level: u8) -> Result<NodeId> {
        let pattern = left.pattern;
        let kind = self.kind();
        if level == 3 {
            if !left.unary_allowed {
                return self
                    .fail("this pattern cannot appear inside a unary pattern without parentheses");
            }
            let operator = self.bump();
            return Ok(match kind {
                TokenKind::KwAs => {
                    let shape = self.tested_type_shape()?;
                    let ty = self.type_not_void(&shape)?;
                    self.add(CastPattern {
                        pattern,
                        as_token: operator,
                        ty,
                    })
                }
                TokenKind::Bang => self.add(NullAssertPattern { pattern, operator }),
                _ => self.add(NullCheckPattern { pattern, operator }),
            });
        }
        let operator = self.bump();
        let right_operand = self.pattern_above(usage, level + 1)?.pattern;
        Ok(if kind == TokenKind::AmpAmp {
            self.add(LogicalAndPattern {
                left_operand: pattern,
                operator,
                right_operand,
            })
        } else {
            self.add(LogicalOrPattern {
                left_operand: pattern,
                operator,
                right_operand,
            })
        })
    }

    fn primary_pattern(&mut self, usage: PatternUse) -> Result<Primary> {
        use TokenKind as T;
        let here = self.here();
        let arguments_end = self.type_parameters_at(here).map(|angles| angles.end);
        let pattern = match self.kind_at(arguments_end.unwrap_or(here)) {
            T::OpenBracket | T::Index => self.list_pattern(usage)?,
            T::OpenBrace => self.map_pattern(usage)?,
            _ => match self.kind() {
                T::KwVar | T::KwFinal => self.variable_pattern(usage, None)?,
                T::OpenParen => self.parenthesized_pattern(usage)?,
                T::KwConst => {
                    let const_keyword = Some(self.bump());
                    self.constant_pattern(const_keyword, Constant::Explicit)?
                }
                T::Lt | T::Gt | T::LtEq | T::GtEq | T::EqEq | T::BangEq => {
                    let operator = self.bump();
                    let operand = self.relational_operand()?;
                    return Ok(Primary {
                        pattern: self.add(RelationalPattern { operator, operand }),
                        unary_allowed: false,
                    });
                }
                _ => self.named_pattern(usage)?,
            },
        };
        Ok(Primary {
            pattern,
            unary_allowed: true,
        })
    }

    fn constant_pattern(
        &mut self,
        const_keyword: Option<TokenId>,
        constant: Constant,
    ) -> Result<NodeId> {
        let expression = self.precedence(EQUALITY, false, constant)?;
        Ok(self.add(ConstantPattern {
            const_keyword,
            expression,
        }))
    }

    fn variable_type(&self, start: Place, required: bool) -> TypeShape {
        let shape = self.type_at(start, required);
        if shape.exists() && matches!(self.kind_at(shape.end), TokenKind::KwAs | TokenKind::KwWhen)
        {
            return TypeShape {
                base: TypeBase::Missing,
                end: start,
                ..shape
            };
        }
        shape
    }

    fn named_pattern(&mut self, usage: PatternUse) -> Result<NodeId> {
        let here = self.here();
        let shape = self.variable_type(here, false);
        if shape.exists() {
            return self.variable_pattern(usage, Some(&shape));
        }
        if !self.is_identifier() {
            return self.constant_pattern(None, Constant::Implicit);
        }
        let mut after = self.past(here);
        let prefixed = self.kind_at(after) == TokenKind::Period;
        if prefixed {
            let name = self.past(after);
            if !is_identifier(self.kind_at(name)) {
                return self.constant_pattern(None, Constant::Implicit);
            }
            after = self.past(name);
        }
        let angles = self.type_arguments_at(after);
        if !angles.is_some_and(|angles| angles.recovered)
            && self.kind_at(angles.map_or(after, |angles| angles.end)) == TokenKind::OpenParen
        {
            return self.object_pattern(usage, prefixed);
        }
        if !prefixed {
            if usage != PatternUse::Matching || self.lexeme(self.cursor) == "_" {
                return self.variable_pattern(usage, None);
            }
            if matches!(self.kind(), TokenKind::KwWhen | TokenKind::KwAs) {
                return self.fail("a pattern variable can't be named 'when' or 'as'");
            }
        }
        self.constant_pattern(None, Constant::Implicit)
    }

    fn variable_pattern(&mut self, usage: PatternUse, shape: Option<&TypeShape>) -> Result<NodeId> {
        let mut keyword = None;
        let mut ty = None;
        if let Some(shape) = shape {
            ty = Some(self.typed(shape)?);
        } else if matches!(self.kind(), TokenKind::KwVar | TokenKind::KwFinal) {
            keyword = Some(self.bump());
            let shape = self.variable_type(self.here(), self.at(TokenKind::OpenParen));
            ty = self.optional_type(&shape)?;
        }
        let name = self.declared_name()?;
        let bare = keyword.is_none() && ty.is_none();
        match usage {
            PatternUse::Declaration => {
                if let Some(keyword) = keyword {
                    return self.fail_at(
                        keyword,
                        "variable patterns in declaration context can't specify 'var' or 'final' \
                         keyword",
                    );
                }
            }
            PatternUse::Matching => {
                if ty.is_some()
                    && let Some(keyword) = keyword
                    && self.kind_of(keyword) == TokenKind::KwVar
                {
                    return self.fail_at(
                        keyword,
                        "variables can't be declared using both 'var' and a type name",
                    );
                }
            }
            PatternUse::Assignment => {
                if !bare {
                    return self
                        .fail_at(name, "a variable can't be declared in a pattern assignment");
                }
            }
        }
        if self.lexeme(name) == "_" {
            return Ok(self.add(WildcardPattern { keyword, ty, name }));
        }
        if matches!(self.kind_of(name), TokenKind::KwWhen | TokenKind::KwAs) {
            return self.fail_at(name, "a pattern variable can't be named 'when' or 'as'");
        }
        if usage == PatternUse::Assignment {
            return Ok(self.add(AssignedVariablePattern { name }));
        }
        Ok(self.add(DeclaredVariablePattern { keyword, ty, name }))
    }

    fn rest_pattern(&mut self, usage: PatternUse) -> Result<NodeId> {
        let operator = self.bump();
        let pattern = if starts_pattern(self.kind()) {
            Some(self.pattern(usage)?)
        } else {
            None
        };
        Ok(self.add(RestPatternElement { operator, pattern }))
    }

    fn list_pattern(&mut self, usage: PatternUse) -> Result<NodeId> {
        let type_arguments = self.pattern_type_arguments()?;
        if self.at(TokenKind::Index) {
            self.split_brackets();
        }
        let left_bracket = self.expect(TokenKind::OpenBracket)?;
        let mark = self.mark();
        self.with_functions(true, |parser| {
            while !parser.at(TokenKind::CloseBracket) {
                let element = if parser.at(TokenKind::PeriodPeriodPeriod) {
                    parser.rest_pattern(usage)?
                } else {
                    parser.pattern(usage)?
                };
                parser.stack.push(element);
                if parser.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            Ok(())
        })?;
        let right_bracket = self.expect(TokenKind::CloseBracket)?;
        let elements = self.finish_list(mark);
        Ok(self.add(ListPattern {
            type_arguments,
            left_bracket,
            elements,
            right_bracket,
        }))
    }

    fn pattern_type_arguments(&mut self) -> Result<Option<NodeId>> {
        if self.at(TokenKind::Lt) {
            self.type_argument_list().map(Some)
        } else {
            Ok(None)
        }
    }

    fn map_pattern(&mut self, usage: PatternUse) -> Result<NodeId> {
        let type_arguments = self.pattern_type_arguments()?;
        let left_bracket = self.expect(TokenKind::OpenBrace)?;
        let mark = self.mark();
        self.with_functions(true, |parser| {
            while !parser.at(TokenKind::CloseBrace) {
                let element = if parser.at(TokenKind::PeriodPeriodPeriod) {
                    parser.rest_pattern(usage)?
                } else {
                    let key = parser.expression()?;
                    let separator = parser.expect(TokenKind::Colon)?;
                    let value = parser.pattern(usage)?;
                    parser.add(MapPatternEntry {
                        key,
                        separator,
                        value,
                    })
                };
                parser.stack.push(element);
                if parser.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            Ok(())
        })?;
        let right_bracket = self.expect(TokenKind::CloseBrace)?;
        let elements = self.finish_list(mark);
        Ok(self.add(MapPattern {
            type_arguments,
            left_bracket,
            elements,
            right_bracket,
        }))
    }

    fn pattern_field_name(&mut self) -> Result<Option<NodeId>> {
        if let Some(colon) = self.eat(TokenKind::Colon) {
            return Ok(Some(self.add(PatternFieldName { name: None, colon })));
        }
        if self.at(TokenKind::OpenParen) || self.next_kind() != TokenKind::Colon {
            return Ok(None);
        }
        let name = Some(self.scoped_name()?);
        let colon = self.bump();
        Ok(Some(self.add(PatternFieldName { name, colon })))
    }

    fn parenthesized_pattern(&mut self, usage: PatternUse) -> Result<NodeId> {
        let here = self.here();
        let after = self.after_group(self.cursor);
        if is_identifier(self.kind_of(after))
            || (self.kind_of(after) == TokenKind::Question && is_identifier(self.kind_after(after)))
        {
            let shape = self.variable_type(here, true);
            if shape.base == TypeBase::Record && shape.functions == 0 && !shape.recovered {
                return self.variable_pattern(usage, Some(&shape));
            }
        }
        let left_parenthesis = self.bump();
        let mark = self.mark();
        let mut record = self.at(TokenKind::CloseParen);
        self.with_functions(true, |parser| {
            while !parser.at(TokenKind::CloseParen) {
                let name = parser.pattern_field_name()?;
                let pattern = parser.pattern(usage)?;
                let comma = parser.eat(TokenKind::Comma).is_some();
                record |= name.is_some() || comma;
                let element = if record {
                    parser.add(PatternField { name, pattern })
                } else {
                    pattern
                };
                parser.stack.push(element);
                if !comma {
                    break;
                }
            }
            Ok(())
        })?;
        let right_parenthesis = self.expect(TokenKind::CloseParen)?;
        if !record && let Some(pattern) = self.stack.pop() {
            return Ok(self.add(ParenthesizedPattern {
                left_parenthesis,
                pattern,
                right_parenthesis,
            }));
        }
        let fields = self.finish_list(mark);
        Ok(self.add(RecordPattern {
            left_parenthesis,
            fields,
            right_parenthesis,
        }))
    }

    fn object_pattern(&mut self, usage: PatternUse, prefixed: bool) -> Result<NodeId> {
        let mut import_prefix = None;
        if prefixed {
            let name = self.bump();
            let period = self.bump();
            import_prefix = Some(self.add(ImportPrefixReference { name, period }));
        }
        let name = self.bump();
        let type_arguments = self.pattern_type_arguments()?;
        let ty = self.add(NamedType {
            import_prefix,
            name,
            type_arguments,
            question: None,
        });
        let left_parenthesis = self.expect(TokenKind::OpenParen)?;
        let mark = self.mark();
        self.with_functions(true, |parser| {
            while !parser.at(TokenKind::CloseParen) {
                let name = parser.pattern_field_name()?;
                let pattern = parser.pattern(usage)?;
                let field = parser.add(PatternField { name, pattern });
                parser.stack.push(field);
                if parser.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            Ok(())
        })?;
        let right_parenthesis = self.expect(TokenKind::CloseParen)?;
        let fields = self.finish_list(mark);
        Ok(self.add(ObjectPattern {
            ty,
            left_parenthesis,
            fields,
            right_parenthesis,
        }))
    }
}
