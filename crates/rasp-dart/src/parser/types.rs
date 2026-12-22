use super::Parser;
use super::kinds::{is_identifier, is_word};
use super::lookahead::{TypeBase, TypeShape};
use crate::Result;
use crate::ast::{
    GenericFunctionType, ImportPrefixReference, NamedType, NodeId, RecordTypeAnnotation,
    RecordTypeAnnotationNamedField, RecordTypeAnnotationNamedFields,
    RecordTypeAnnotationPositionalField, TypeArgumentList, TypeParameter, TypeParameterList,
};
use crate::token::TokenKind;

impl Parser {
    pub(super) fn required_type(&mut self) -> Result<NodeId> {
        let shape = self.type_here(true);
        self.type_not_void(&shape)
    }

    pub(super) fn type_not_void(&mut self, shape: &TypeShape) -> Result<NodeId> {
        if shape.base == TypeBase::Void && shape.functions == 0 {
            return self.fail("'void' can't be used here");
        }
        self.typed(shape)
    }

    pub(super) fn type_or_void(&mut self) -> Result<NodeId> {
        let shape = self.type_here(true);
        self.typed(&shape)
    }

    pub(super) fn optional_type(&mut self, shape: &TypeShape) -> Result<Option<NodeId>> {
        if shape.is_missing() {
            Ok(None)
        } else {
            self.typed(shape).map(Some)
        }
    }

    pub(super) fn typed(&mut self, shape: &TypeShape) -> Result<NodeId> {
        self.nested(|parser| parser.build_type(shape))
    }

    fn build_type(&mut self, shape: &TypeShape) -> Result<NodeId> {
        let nullable = shape.question.is_some();
        let marked = nullable || shape.functions > 0;
        let mut ty = match shape.base {
            TypeBase::Missing => return self.fail("expected a type"),
            TypeBase::Bare => None,
            TypeBase::Void => {
                let name = self.bump();
                if self.at(TokenKind::Lt) && self.type_arguments_at(self.here()).is_some() {
                    return self.fail("type 'void' can't have type arguments");
                }
                Some(self.add(NamedType {
                    import_prefix: None,
                    name,
                    type_arguments: None,
                    question: None,
                }))
            }
            TypeBase::Named => Some(self.named_type(marked)?),
            TypeBase::Record => Some(self.record_type(marked)?),
        };
        for left in (0..shape.functions).rev() {
            let function_keyword = self.bump();
            let type_parameters = self.type_parameters(false)?;
            let parameters = self.function_type_parameters()?;
            let question = if left > 0 || nullable {
                self.eat(TokenKind::Question)
            } else {
                None
            };
            ty = Some(self.add(GenericFunctionType {
                return_type: ty,
                function_keyword,
                type_parameters,
                parameters,
                question,
            }));
        }
        match ty {
            Some(ty) => Ok(ty),
            None => self.fail("expected a type"),
        }
    }

    fn named_type(&mut self, marked: bool) -> Result<NodeId> {
        if !is_identifier(self.kind()) {
            return self.fail("expected a type");
        }
        let mut name = self.bump();
        let mut import_prefix = None;
        if let Some(period) = self.eat(TokenKind::Period) {
            if !is_identifier(self.kind()) && !self.at(TokenKind::KwVoid) {
                return self.fail("expected a type");
            }
            import_prefix = Some(self.add(ImportPrefixReference { name, period }));
            name = self.bump();
        }
        let type_arguments = self.type_arguments()?;
        let question = if marked {
            self.eat(TokenKind::Question)
        } else {
            None
        };
        Ok(self.add(NamedType {
            import_prefix,
            name,
            type_arguments,
            question,
        }))
    }

    pub(super) fn type_arguments(&mut self) -> Result<Option<NodeId>> {
        if !self.at(TokenKind::Lt) || self.type_arguments_at(self.here()).is_none() {
            return Ok(None);
        }
        self.type_argument_list().map(Some)
    }

    pub(super) fn type_argument_list(&mut self) -> Result<NodeId> {
        let left_bracket = self.expect(TokenKind::Lt)?;
        let mark = self.mark();
        loop {
            if self.at(TokenKind::At) {
                return self.fail("type arguments can't have annotations");
            }
            let argument = self.type_or_void()?;
            self.stack.push(argument);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        let right_bracket = self.close_angle()?;
        let arguments = self.finish_list(mark);
        Ok(self.add(TypeArgumentList {
            left_bracket,
            arguments,
            right_bracket,
        }))
    }

    pub(super) fn type_parameters(&mut self, variance: bool) -> Result<Option<NodeId>> {
        let Some(left_bracket) = self.eat(TokenKind::Lt) else {
            return Ok(None);
        };
        let mark = self.mark();
        loop {
            let parameter = self.type_parameter(variance)?;
            self.stack.push(parameter);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        let right_bracket = self.close_angle()?;
        let type_parameters = self.finish_list(mark);
        Ok(Some(self.add(TypeParameterList {
            left_bracket,
            type_parameters,
            right_bracket,
        })))
    }

    fn at_variance(&self) -> bool {
        let next = self.next_kind();
        matches!(
            self.kind(),
            TokenKind::KwIn | TokenKind::KwOut | TokenKind::KwInout
        ) && is_word(next)
            && (next != TokenKind::KwExtends || self.at(TokenKind::KwIn))
    }

    fn type_parameter(&mut self, variance: bool) -> Result<NodeId> {
        let metadata = self.metadata()?;
        let mut variance_keyword = None;
        if variance && self.at_variance() {
            self.require(self.features.variance, self.cursor, "variance")?;
            variance_keyword = Some(self.bump());
            if self.at_variance() {
                return self.fail("each type parameter can have at most one variance modifier");
            }
        }
        let name = self.type_variable_name()?;
        let extends_keyword = self.eat(TokenKind::KwExtends);
        let bound = match extends_keyword {
            Some(_) => Some(self.required_type()?),
            None => None,
        };
        Ok(self.add(TypeParameter {
            metadata,
            variance_keyword,
            name,
            extends_keyword,
            bound,
        }))
    }

    fn record_type(&mut self, marked: bool) -> Result<NodeId> {
        self.require(self.features.records, self.cursor, "records")?;
        let left_parenthesis = self.expect(TokenKind::OpenParen)?;
        let mark = self.mark();
        let mut named_fields = None;
        let mut comma = false;
        while !self.at(TokenKind::CloseParen) {
            if self.at(TokenKind::OpenBrace) {
                named_fields = Some(self.named_record_fields()?);
                break;
            }
            let field = self.positional_record_field()?;
            self.stack.push(field);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
            comma = true;
        }
        let count = self.mark() - mark;
        if count == 1 && named_fields.is_none() && !comma {
            return self
                .fail("a record type with exactly one positional field requires a trailing comma");
        }
        let right_parenthesis = self.expect(TokenKind::CloseParen)?;
        let positional_fields = self.finish_list(mark);
        let question = if marked {
            self.eat(TokenKind::Question)
        } else {
            None
        };
        Ok(self.add(RecordTypeAnnotation {
            left_parenthesis,
            positional_fields,
            named_fields,
            right_parenthesis,
            question,
        }))
    }

    fn positional_record_field(&mut self) -> Result<NodeId> {
        let metadata = self.metadata()?;
        let ty = self.type_or_void()?;
        let name = if self.is_identifier() {
            Some(self.scoped_name()?)
        } else {
            None
        };
        Ok(self.add(RecordTypeAnnotationPositionalField { metadata, ty, name }))
    }

    fn named_record_fields(&mut self) -> Result<NodeId> {
        let left_bracket = self.expect(TokenKind::OpenBrace)?;
        let mark = self.mark();
        while !self.at(TokenKind::CloseBrace) {
            let metadata = self.metadata()?;
            let ty = self.type_or_void()?;
            let name = self.scoped_name()?;
            let field = self.add(RecordTypeAnnotationNamedField { metadata, ty, name });
            self.stack.push(field);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        if self.mark() == mark {
            return self.fail("the list of named fields in a record type can't be empty");
        }
        let right_bracket = self.expect(TokenKind::CloseBrace)?;
        let fields = self.finish_list(mark);
        Ok(self.add(RecordTypeAnnotationNamedFields {
            left_bracket,
            fields,
            right_bracket,
        }))
    }
}
