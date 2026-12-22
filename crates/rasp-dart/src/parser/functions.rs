use super::modifiers::Modifiers;
use super::{BodyKind, LoopState, Parser};
use crate::Result;
use crate::ast::{
    Block, BlockFunctionBody, EmptyFunctionBody, ExpressionFunctionBody, FieldFormalParameter,
    FormalParameterDefaultClause, FormalParameterList, FunctionTypedFormalParameterSuffix,
    NativeFunctionBody, NodeId, ParameterKind, RegularFormalParameter, SuperFormalParameter,
};
use crate::token::{TokenId, TokenKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ParameterOwner {
    WithoutCovariant,
    Primary,
    FunctionType,
    Typedef,
    Inline,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BodyUse {
    Closure,
    Concrete,
    Abstract,
}

impl Parser {
    pub(super) fn closure_parameters(&mut self) -> Result<NodeId> {
        self.formal_parameters(ParameterOwner::Other)
    }

    pub(super) fn closure_body(&mut self) -> Result<NodeId> {
        self.function_body(BodyUse::Closure)
    }

    pub(super) fn function_type_parameters(&mut self) -> Result<NodeId> {
        self.formal_parameters(ParameterOwner::FunctionType)
    }

    pub(super) fn formal_parameters(&mut self, owner: ParameterOwner) -> Result<NodeId> {
        let left_parenthesis = self.expect(TokenKind::OpenParen)?;
        let mark = self.mark();
        let mut left_delimiter = None;
        let mut right_delimiter = None;
        while !self.at(TokenKind::CloseParen) {
            let (kind, close) = match self.kind() {
                TokenKind::OpenBracket => {
                    (ParameterKind::OptionalPositional, TokenKind::CloseBracket)
                }
                TokenKind::OpenBrace => (ParameterKind::OptionalNamed, TokenKind::CloseBrace),
                TokenKind::Index => {
                    return self.fail("optional parameter lists cannot be empty");
                }
                _ => {
                    self.formal_parameter(ParameterKind::RequiredPositional, owner)?;
                    if self.eat(TokenKind::Comma).is_none() {
                        break;
                    }
                    continue;
                }
            };
            left_delimiter = Some(self.bump());
            if self.at(close) {
                return self.fail("optional parameter lists cannot be empty");
            }
            while !self.at(close) {
                self.formal_parameter(kind, owner)?;
                if self.eat(TokenKind::Comma).is_none() {
                    break;
                }
            }
            right_delimiter = Some(self.expect(close)?);
            break;
        }
        let right_parenthesis = self.expect(TokenKind::CloseParen)?;
        let parameters = self.finish_list(mark);
        Ok(self.add(FormalParameterList {
            left_parenthesis,
            left_delimiter,
            parameters,
            right_delimiter,
            right_parenthesis,
        }))
    }

    fn parameter_modifiers(
        &mut self,
        kind: ParameterKind,
        owner: ParameterOwner,
    ) -> Result<Modifiers> {
        use TokenKind as T;
        if !self.at_modifier() {
            return Ok(Modifiers::default());
        }
        let modifiers = self.modifiers()?;
        self.refuse(
            &modifiers,
            &[
                T::KwConst,
                T::KwAbstract,
                T::KwExternal,
                T::KwLate,
                T::KwStatic,
                T::KwAugment,
            ],
        )?;
        if kind != ParameterKind::OptionalNamed {
            self.refuse(&modifiers, &[T::KwRequired])?;
        }
        match owner {
            ParameterOwner::WithoutCovariant => self.refuse(&modifiers, &[T::KwCovariant])?,
            ParameterOwner::Primary => {
                if !(self.features.primary_constructors && modifiers.has(T::KwVar)) {
                    self.refuse(&modifiers, &[T::KwCovariant])?;
                }
            }
            ParameterOwner::FunctionType => self.refuse(&modifiers, &[T::KwVar, T::KwFinal])?,
            _ => {}
        }
        if owner != ParameterOwner::Primary && self.features.primary_constructors {
            self.refuse(&modifiers, &[T::KwVar, T::KwFinal])?;
        }
        Ok(modifiers)
    }

    fn parameter_type(&mut self, owner: ParameterOwner) -> Result<Option<NodeId>> {
        let here = self.here();
        let mut shape = self.type_at(here, owner == ParameterOwner::FunctionType);
        if shape.is_missing()
            && (self.at(TokenKind::Period)
                || (self.is_identifier() && self.next_kind() == TokenKind::Period))
        {
            shape = self.type_at(here, true);
        }
        self.optional_type(&shape)
    }

    fn formal_parameter(&mut self, kind: ParameterKind, owner: ParameterOwner) -> Result<()> {
        let parameter = self.nested(|parser| parser.build_parameter(kind, owner))?;
        self.stack.push(parameter);
        Ok(())
    }

    fn build_parameter(&mut self, kind: ParameterKind, owner: ParameterOwner) -> Result<NodeId> {
        let metadata = self.metadata()?;
        let modifiers = self.parameter_modifiers(kind, owner)?;
        let required_keyword = modifiers.get(TokenKind::KwRequired);
        let kind = if required_keyword.is_some() {
            ParameterKind::RequiredNamed
        } else {
            kind
        };
        let covariant_keyword = modifiers.get(TokenKind::KwCovariant);
        let const_final_or_var_keyword = modifiers.variable_keyword();
        let ty = self.parameter_type(owner)?;
        let primary = owner == ParameterOwner::Primary;
        let function_type = owner == ParameterOwner::FunctionType;
        if !primary && ty.is_some() {
            self.refuse(&modifiers, &[TokenKind::KwVar])?;
        }
        let field = if function_type {
            None
        } else {
            self.parameter_field()?
        };
        if primary && field.is_some() {
            self.refuse(&modifiers, &[TokenKind::KwVar, TokenKind::KwFinal])?;
        }
        let name = if field.is_some() {
            Some(self.member_name_or_new()?)
        } else if function_type
            && !kind.is_named()
            && !self.is_word()
            && !matches!(self.kind(), TokenKind::OpenParen | TokenKind::Lt)
        {
            None
        } else {
            Some(self.scoped_name()?)
        };
        let function_typed_suffix = match name {
            Some(name) if self.kind_of(name) == TokenKind::KwNew => None,
            _ => self.parameter_suffix()?,
        };
        if function_typed_suffix.is_some() {
            if !primary {
                self.refuse(&modifiers, &[TokenKind::KwVar, TokenKind::KwFinal])?;
            }
        } else if function_type && ty.is_none() {
            return self.fail("expected a type");
        }
        let default_clause = self.default_clause(kind, owner)?;
        let Some((keyword, period)) = field else {
            return Ok(self.add(RegularFormalParameter {
                kind,
                metadata,
                required_keyword,
                covariant_keyword,
                const_final_or_var_keyword,
                ty,
                name,
                function_typed_suffix,
                default_clause,
            }));
        };
        let Some(name) = name else {
            return self.fail("expected an identifier");
        };
        if self.kind_of(keyword) == TokenKind::KwThis {
            return Ok(self.add(FieldFormalParameter {
                kind,
                metadata,
                required_keyword,
                covariant_keyword,
                const_final_or_var_keyword,
                ty,
                this_keyword: keyword,
                period,
                name,
                function_typed_suffix,
                default_clause,
            }));
        }
        self.require(self.features.super_parameters, keyword, "super-parameters")?;
        Ok(self.add(SuperFormalParameter {
            kind,
            metadata,
            required_keyword,
            covariant_keyword,
            const_final_or_var_keyword,
            ty,
            super_keyword: keyword,
            period,
            name,
            function_typed_suffix,
            default_clause,
        }))
    }

    fn parameter_field(&mut self) -> Result<Option<(TokenId, TokenId)>> {
        if !matches!(self.kind(), TokenKind::KwThis | TokenKind::KwSuper) {
            return Ok(None);
        }
        let keyword = self.bump();
        let period = self.expect(TokenKind::Period)?;
        Ok(Some((keyword, period)))
    }

    fn parameter_suffix(&mut self) -> Result<Option<NodeId>> {
        if !matches!(self.kind(), TokenKind::Lt | TokenKind::OpenParen) {
            return Ok(None);
        }
        let type_parameters = self.type_parameters(false)?;
        let formal_parameters = self.formal_parameters(ParameterOwner::Inline)?;
        let question = self.eat(TokenKind::Question);
        Ok(Some(self.add(FunctionTypedFormalParameterSuffix {
            type_parameters,
            formal_parameters,
            question,
        })))
    }

    fn default_clause(
        &mut self,
        kind: ParameterKind,
        owner: ParameterOwner,
    ) -> Result<Option<NodeId>> {
        if !matches!(self.kind(), TokenKind::Eq | TokenKind::Colon) {
            return Ok(None);
        }
        let refused = match kind {
            ParameterKind::RequiredPositional => true,
            ParameterKind::OptionalPositional if self.at(TokenKind::Colon) => true,
            _ => matches!(
                owner,
                ParameterOwner::FunctionType | ParameterOwner::Typedef | ParameterOwner::Inline
            ),
        };
        if refused {
            return self.fail("this parameter can't have a default value");
        }
        let separator = self.bump();
        let value = self.expression()?;
        Ok(Some(
            self.add(FormalParameterDefaultClause { separator, value }),
        ))
    }

    fn async_marker(&mut self) -> Result<(Option<TokenId>, Option<TokenId>)> {
        let keyword = match self.kind() {
            TokenKind::KwAsync | TokenKind::KwSync => self.bump(),
            _ => {
                self.body_kind = BodyKind::Sync;
                return Ok((None, None));
            }
        };
        let star = self.eat(TokenKind::Star);
        self.body_kind = match (self.kind_of(keyword), star) {
            (TokenKind::KwAsync, None) => BodyKind::Async,
            (TokenKind::KwAsync, Some(_)) => BodyKind::AsyncStar,
            (_, Some(_)) => BodyKind::SyncStar,
            (_, None) => {
                return self.fail_at(
                    keyword,
                    "the modifier 'sync' must be followed by a star ('*')",
                );
            }
        };
        Ok((Some(keyword), star))
    }

    pub(super) fn function_body(&mut self, usage: BodyUse) -> Result<NodeId> {
        let body_kind = self.body_kind;
        let loop_state = std::mem::replace(&mut self.loop_state, LoopState::Outside);
        let body = self.nested(|parser| parser.build_body(usage))?;
        self.body_kind = body_kind;
        self.loop_state = loop_state;
        Ok(body)
    }

    fn build_body(&mut self, usage: BodyUse) -> Result<NodeId> {
        let (keyword, star) = self.async_marker()?;
        match self.kind() {
            TokenKind::KwNative => self.native_body(),
            TokenKind::Semicolon => {
                if usage != BodyUse::Abstract || keyword.is_some() {
                    return self.fail("a function body must be provided");
                }
                let semicolon = self.bump();
                Ok(self.add(EmptyFunctionBody { semicolon }))
            }
            TokenKind::Arrow => {
                let function_definition = self.bump();
                let expression = self.value()?;
                let semicolon = if usage == BodyUse::Closure {
                    None
                } else {
                    Some(self.semicolon()?)
                };
                Ok(self.add(ExpressionFunctionBody {
                    keyword,
                    star,
                    function_definition,
                    expression,
                    semicolon,
                }))
            }
            TokenKind::OpenBrace => {
                let block = self.block()?;
                Ok(self.add(BlockFunctionBody {
                    keyword,
                    star,
                    block,
                }))
            }
            _ => self.fail("a function body must be provided"),
        }
    }

    fn native_body(&mut self) -> Result<NodeId> {
        let native_keyword = self.bump();
        let string_literal = if self.at(TokenKind::String) {
            Some(self.strings()?)
        } else {
            None
        };
        if !self.at(TokenKind::Semicolon) {
            return self.unsupported(native_keyword, "native functions can't have a body");
        }
        let semicolon = self.bump();
        Ok(self.add(NativeFunctionBody {
            native_keyword,
            string_literal,
            semicolon,
        }))
    }

    pub(super) fn block(&mut self) -> Result<NodeId> {
        let left_bracket = self.expect(TokenKind::OpenBrace)?;
        let mark = self.mark();
        while !self.at(TokenKind::CloseBrace) {
            let statement = self.statement()?;
            self.stack.push(statement);
        }
        let right_bracket = self.bump();
        let statements = self.finish_list(mark);
        Ok(self.add(Block {
            left_bracket,
            statements,
            right_bracket,
        }))
    }
}
