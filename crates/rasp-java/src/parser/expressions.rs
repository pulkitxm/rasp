use super::tag::Tag;
use super::{Parse, Parser};
use crate::ast::{BinaryOp, Data, Flags, Id, LiteralKind, UnaryOp, Variable};
use crate::number;
use crate::token::Keyword;

const RELATIONAL: u8 = 7;

const fn precedence(op: BinaryOp) -> u8 {
    match op {
        BinaryOp::Or => 1,
        BinaryOp::And => 2,
        BinaryOp::BitOr => 3,
        BinaryOp::BitXor => 4,
        BinaryOp::BitAnd => 5,
        BinaryOp::Equal | BinaryOp::NotEqual => 6,
        BinaryOp::Less | BinaryOp::LessEqual | BinaryOp::Greater | BinaryOp::GreaterEqual => {
            RELATIONAL
        }
        BinaryOp::ShiftLeft | BinaryOp::ShiftRight | BinaryOp::UnsignedShiftRight => 8,
        BinaryOp::Plus | BinaryOp::Minus => 9,
        BinaryOp::Multiply | BinaryOp::Divide | BinaryOp::Remainder => 10,
    }
}

impl<'s> Parser<'s, '_> {
    pub fn expression(&mut self) -> Parse<Id> {
        self.nested(Self::assignment)
    }

    fn assignment(&mut self) -> Parse<Id> {
        let target = self.conditional()?;
        let start = self.start_of(target);
        match self.tag() {
            Tag::Assign => {
                self.advance();
                let value = self.nested(Self::assignment)?;
                Ok(self.node(start, Data::Assignment { target, value }))
            }
            Tag::Compound(op) => {
                self.advance();
                let value = self.nested(Self::assignment)?;
                Ok(self.node(start, Data::CompoundAssignment { op, target, value }))
            }
            _ => Ok(target),
        }
    }

    pub fn conditional(&mut self) -> Parse<Id> {
        let mut branches = Vec::new();
        let mut last = self.binary(1)?;
        while self.tag() == Tag::Question {
            self.advance();
            let then = self.expression()?;
            self.expect(Tag::Colon)?;
            branches.push((last, then));
            last = self.binary(1)?;
        }
        while let Some((condition, then)) = branches.pop() {
            let start = self.start_of(condition);
            last = self.node(
                start,
                Data::Conditional {
                    condition,
                    then,
                    otherwise: last,
                },
            );
        }
        Ok(last)
    }

    fn binary(&mut self, minimum: u8) -> Parse<Id> {
        let mut left = self.unary()?;
        let mut links = 0;
        loop {
            match self.tag() {
                Tag::Binary(op) if precedence(op) >= minimum => {
                    self.advance();
                    let right = self.binary(precedence(op) + 1)?;
                    let start = self.start_of(left);
                    left = self.node(start, Data::Binary { op, left, right });
                }
                Tag::Key(Keyword::InstanceOf) if minimum <= RELATIONAL => {
                    self.link(&mut links)?;
                    self.advance();
                    let target = self.instance_target()?;
                    let start = self.start_of(left);
                    left = self.node(start, Data::InstanceOf { expr: left, target });
                }
                _ => return Ok(left),
            }
        }
    }

    fn prefix(&mut self, op: UnaryOp) -> Parse<Id> {
        let start = self.start();
        self.advance();
        let expr = self.nested(Self::unary)?;
        Ok(self.node(start, Data::Unary { op, expr }))
    }

    fn unary(&mut self) -> Parse<Id> {
        match self.tag() {
            Tag::Binary(BinaryOp::Plus) => self.prefix(UnaryOp::Plus),
            Tag::Binary(BinaryOp::Minus) => {
                if matches!(self.peek(1), Tag::Int | Tag::Long) && self.is_decimal(self.at + 1) {
                    let start = self.start();
                    self.advance();
                    let literal = self.literal(start)?;
                    return self.postfix(literal);
                }
                self.prefix(UnaryOp::Minus)
            }
            Tag::Not => self.prefix(UnaryOp::Not),
            Tag::Complement => self.prefix(UnaryOp::Complement),
            Tag::Increment => self.prefix(UnaryOp::PreIncrement),
            Tag::Decrement => self.prefix(UnaryOp::PreDecrement),
            Tag::LeftParen => self.parenthesized(),
            Tag::Key(Keyword::Switch) => self.switch_expression(),
            Tag::At => self.annotated_reference(),
            _ => {
                let primary = self.primary()?;
                self.postfix(primary)
            }
        }
    }

    fn is_decimal(&self, at: usize) -> bool {
        !self.text_at(at).starts_with('0')
    }

    fn postfix(&mut self, primary: Id) -> Parse<Id> {
        let mut expr = self.selectors(primary)?;
        let mut links = 0;
        loop {
            let op = match self.tag() {
                Tag::Increment => UnaryOp::PostIncrement,
                Tag::Decrement => UnaryOp::PostDecrement,
                _ => return Ok(expr),
            };
            self.link(&mut links)?;
            self.advance();
            let start = self.start_of(expr);
            expr = self.node(start, Data::Unary { op, expr });
        }
    }

    fn literal(&mut self, start: u32) -> Parse<Id> {
        let tag = self.tag();
        let kind = match tag {
            Tag::Int => LiteralKind::Int,
            Tag::Long => LiteralKind::Long,
            Tag::Float => LiteralKind::Float,
            Tag::Double => LiteralKind::Double,
            Tag::Char => LiteralKind::Char,
            Tag::String => LiteralKind::String,
            Tag::Text => LiteralKind::TextBlock,
            Tag::Null => LiteralKind::Null,
            _ => LiteralKind::Boolean,
        };
        let long = tag == Tag::Long;
        if (tag == Tag::Int || long) && !number::fits(self.text(), long, start != self.start()) {
            let message = format!("integer number too large: {}", self.text());
            return self.fail(&message);
        }
        self.advance();
        Ok(self.node(start, Data::Literal { kind }))
    }

    fn parenthesized(&mut self) -> Parse<Id> {
        let after = self.after_parens(self.at);
        if !self.lambdas_refused && after.is_some_and(|at| self.tag_at(at) == Tag::Arrow) {
            let lambda = self.explicit_lambda()?;
            return self.postfix(lambda);
        }
        if let Some(after) = after
            && self.starts_cast(after)
        {
            let start = self.start();
            self.advance();
            let ty = self.cast_type(start)?;
            self.expect(Tag::RightParen)?;
            let expr = self.nested(Self::unary)?;
            return Ok(self.node(start, Data::TypeCast { ty, expr }));
        }
        let start = self.start();
        self.advance();
        let expr = self.expression()?;
        self.expect(Tag::RightParen)?;
        let parens = self.node(start, Data::Parenthesized { expr });
        self.postfix(parens)
    }

    fn starts_cast(&self, after: usize) -> bool {
        let open = self.at + 1;
        let Some(mut at) = self.skip_type(open) else {
            return false;
        };
        while self.tag_at(at) == Tag::AND {
            match self.skip_type(at + 1) {
                Some(next) => at = next,
                None => return false,
            }
        }
        if at + 1 != after {
            return false;
        }
        if self.is_only_a_type(open..at) {
            return true;
        }
        match self.tag_at(after) {
            Tag::Not
            | Tag::Complement
            | Tag::LeftParen
            | Tag::Identifier
            | Tag::Underscore
            | Tag::Key(
                Keyword::This
                | Keyword::Super
                | Keyword::New
                | Keyword::Switch
                | Keyword::Void
                | Keyword::Assert
                | Keyword::Enum,
            ) => true,
            tag => tag.is_literal() || tag.is_primitive(),
        }
    }

    fn is_only_a_type(&self, range: std::ops::Range<usize>) -> bool {
        let mut at = range.start;
        while at < range.end {
            at = self.skip_annotations(at).unwrap_or(at);
            let tag = self.tag_at(at);
            let closes = tag.closing_angles() > 0
                && matches!(
                    self.tag_at(at + 1),
                    Tag::RightParen | Tag::LeftBracket | Tag::AND
                );
            let lone = tag.is_primitive_or_void() && self.tag_at(at + 1) == Tag::RightParen;
            if closes || lone || tag == Tag::LeftBracket {
                return true;
            }
            at += 1;
        }
        false
    }

    fn cast_type(&mut self, start: u32) -> Parse<Id> {
        let first = self.parse_type()?;
        if self.tag() != Tag::AND {
            return Ok(first);
        }
        let mut bounds = vec![first];
        while self.eat(Tag::AND) {
            bounds.push(self.parse_type()?);
        }
        Ok(self.node(start, Data::IntersectionType { bounds }))
    }

    fn primary(&mut self) -> Parse<Id> {
        let tag = self.tag();
        match tag {
            Tag::Identifier | Tag::Underscore
                if self.peek(1) == Tag::Arrow && !self.lambdas_refused =>
            {
                let start = self.start();
                let param = self.inferred_parameter();
                self.lambda(start, vec![param])
            }
            Tag::Identifier
                if !self.is_lenient && self.peek(1) == Tag::LeftParen && self.word("yield") =>
            {
                self.fail("a call of a method named 'yield' must be qualified")
            }
            Tag::Identifier => self.ident(),
            Tag::Key(Keyword::This) => {
                let name = self.keyword_name();
                Ok(name)
            }
            Tag::Key(Keyword::Super) => {
                let name = self.keyword_name();
                self.require_after_super()?;
                Ok(name)
            }
            Tag::Key(Keyword::New) => self.creation(None),
            Tag::Key(Keyword::Void) => {
                let ty = self.primitive();
                self.class_literal(ty)
            }
            Tag::LESS => self.generic_constructor_call(),
            _ if tag.is_literal() => self.literal(self.start()),
            _ if tag.is_primitive() => {
                let ty = self.primitive();
                let ty = self.dimensions(ty)?;
                self.after_expression_type(ty)
            }
            _ => {
                let message = format!("expected an expression, found {}", self.found());
                self.fail(&message)
            }
        }
    }

    fn annotated_reference(&mut self) -> Parse<Id> {
        let start = self.start();
        let annotations = self.annotations(true)?;
        let primary = self.primary()?;
        let reference = self.selectors(primary)?;
        let end = self.ast[reference].end;
        let Data::MemberReference { expr: ty, .. } = self.ast[reference].data else {
            return self.fail_at(start, "annotations are not allowed here");
        };
        let start = match self.ast[ty].data {
            Data::ArrayType { .. } | Data::MemberSelect { .. } => self.start_of(ty),
            _ => start,
        };
        let annotated = self
            .ast
            .push(start, end, Data::AnnotatedType { annotations, ty });
        if let Data::MemberReference { expr, .. } = &mut self.ast[reference].data {
            *expr = annotated;
        }
        Ok(reference)
    }

    fn keyword_name(&mut self) -> Id {
        let start = self.start();
        let name = self.text();
        self.advance();
        self.node(start, Data::Identifier { name })
    }

    fn require_after_super(&mut self) -> Parse<()> {
        match self.tag() {
            Tag::LeftParen | Tag::DoubleColon => Ok(()),
            Tag::Dot if matches!(self.peek(1), Tag::Identifier | Tag::LESS) => Ok(()),
            _ => {
                let message = format!("expected '.', found {}", self.found());
                self.fail(&message)
            }
        }
    }

    fn class_literal(&mut self, ty: Id) -> Parse<Id> {
        self.expect(Tag::Dot)?;
        self.expect(Tag::Key(Keyword::Class))?;
        let start = self.start_of(ty);
        Ok(self.node(
            start,
            Data::MemberSelect {
                expr: ty,
                name: "class",
            },
        ))
    }

    fn after_expression_type(&mut self, ty: Id) -> Parse<Id> {
        if self.tag() == Tag::DoubleColon {
            return Ok(ty);
        }
        if self.is_annotated(ty) {
            return self.fail("annotations are not allowed before '.class'");
        }
        self.class_literal(ty)
    }

    fn is_annotated(&self, ty: Id) -> bool {
        match &self.ast[ty].data {
            Data::AnnotatedType { .. } => true,
            Data::ArrayType { element } => self.is_annotated(*element),
            _ => false,
        }
    }

    fn generic_constructor_call(&mut self) -> Parse<Id> {
        let start = self.start();
        let type_args = self.explicit_type_arguments()?;
        if !matches!(self.tag(), Tag::Key(Keyword::This | Keyword::Super))
            || self.peek(1) != Tag::LeftParen
        {
            return self.fail("expected 'this' or 'super' after type arguments");
        }
        let select = self.keyword_name();
        self.ast[select].start = start;
        self.call(type_args, select)
    }

    fn call(&mut self, type_args: Vec<Id>, select: Id) -> Parse<Id> {
        let args = self.arguments()?;
        let start = self.start_of(select);
        Ok(self.node(
            start,
            Data::MethodInvocation {
                type_args,
                select,
                args,
            },
        ))
    }

    pub fn arguments(&mut self) -> Parse<Vec<Id>> {
        self.with_lambdas_refused(false, Self::argument_list)
    }

    fn argument_list(&mut self) -> Parse<Vec<Id>> {
        self.expect(Tag::LeftParen)?;
        let mut args = Vec::new();
        if self.eat(Tag::RightParen) {
            return Ok(args);
        }
        loop {
            args.push(self.expression()?);
            if !self.eat(Tag::Comma) {
                break;
            }
        }
        self.expect(Tag::RightParen)?;
        Ok(args)
    }

    pub fn is_name_path(&self, expr: Id) -> bool {
        let mut current = expr;
        loop {
            match &self.ast[current].data {
                Data::Identifier { name } => return *name != "this" && *name != "super",
                Data::MemberSelect { expr, name }
                    if !matches!(*name, "class" | "this" | "super") =>
                {
                    current = *expr;
                }
                _ => return false,
            }
        }
    }

    fn selectors(&mut self, primary: Id) -> Parse<Id> {
        let mut expr = primary;
        let mut links = 0;
        loop {
            expr = match self.tag() {
                Tag::Dot if self.follows_integer() => {
                    return self.fail("an integer has no members");
                }
                Tag::Dot => self.selector(expr)?,
                Tag::LeftParen if self.is_callable(expr) => self.call(Vec::new(), expr)?,
                Tag::LeftBracket if self.peek(1) == Tag::RightBracket => {
                    self.expression_type(expr)?
                }
                Tag::LeftBracket => {
                    self.advance();
                    let index = self.expression()?;
                    self.expect(Tag::RightBracket)?;
                    let start = self.start_of(expr);
                    self.node(start, Data::ArrayAccess { expr, index })
                }
                Tag::At if self.is_name_path(expr) => self.expression_type(expr)?,
                Tag::LESS if self.starts_member_reference(self.at) && self.is_name_path(expr) => {
                    self.expression_type(expr)?
                }
                Tag::DoubleColon => {
                    self.link(&mut links)?;
                    let start = self.start_of(expr);
                    self.member_reference(expr, start)?
                }
                _ => return Ok(expr),
            };
        }
    }

    fn follows_integer(&self) -> bool {
        let before = self.at.checked_sub(1);
        before.is_some_and(|before| self.tag_at(before) == Tag::Int)
    }

    fn is_callable(&self, expr: Id) -> bool {
        let node = &self.ast[expr];
        node.end == self.previous_end
            && match &node.data {
                Data::Identifier { .. } => true,
                Data::MemberSelect { name, .. } => *name != "class" && *name != "this",
                _ => false,
            }
    }

    fn expression_type(&mut self, base: Id) -> Parse<Id> {
        if !self.is_name_path(base) {
            let message = format!("expected an expression, found {}", self.found());
            return self.fail(&message);
        }
        let from = self.at;
        let ty = self.type_rest(base)?;
        let annotated = (from..self.at)
            .find(|&at| self.tag_at(at) == Tag::Dot && self.tag_at(at + 1) == Tag::At);
        if let Some(dot) = annotated {
            return self.fail_at(self.tok(dot + 1).start, "annotations are not allowed here");
        }
        let generic = self
            .toks
            .get(self.at.wrapping_sub(1))
            .is_some_and(|tok| tok.tag.closing_angles() > 0);
        if generic && self.tag() == Tag::At {
            return self.fail("annotations are not allowed here");
        }
        let ty = self.dimensions(ty)?;
        self.after_expression_type(ty)
    }

    fn member_reference(&mut self, expr: Id, start: u32) -> Parse<Id> {
        self.expect(Tag::DoubleColon)?;
        let type_args = self.explicit_type_arguments()?;
        let is_new = self.eat(Tag::Key(Keyword::New));
        let name = if is_new { "new" } else { self.identifier()? };
        Ok(self.node(
            start,
            Data::MemberReference {
                expr,
                type_args,
                name,
                is_new,
            },
        ))
    }

    fn selector(&mut self, expr: Id) -> Parse<Id> {
        self.advance();
        let start = self.start_of(expr);
        match self.tag() {
            Tag::Identifier => self.select_name(expr),
            Tag::Key(Keyword::New) => self.creation(Some(expr)),
            Tag::Key(Keyword::This | Keyword::Class) if self.is_name_path(expr) => {
                let name = self.text();
                self.advance();
                Ok(self.node(start, Data::MemberSelect { expr, name }))
            }
            Tag::Key(Keyword::Super) => {
                let name = self.text();
                self.advance();
                self.require_after_super()?;
                Ok(self.node(start, Data::MemberSelect { expr, name }))
            }
            Tag::LESS => {
                let type_args = self.explicit_type_arguments()?;
                let name = if self.tag() == Tag::Key(Keyword::Super) {
                    let name = self.text();
                    self.advance();
                    name
                } else {
                    self.identifier()?
                };
                let select = self.node(start, Data::MemberSelect { expr, name });
                self.call(type_args, select)
            }
            _ => {
                let message = format!("expected a name, found {}", self.found());
                self.fail(&message)
            }
        }
    }

    fn creation(&mut self, enclosing: Option<Id>) -> Parse<Id> {
        let start = enclosing.map_or_else(|| self.start(), |id| self.start_of(id));
        self.advance();
        let type_args = self.explicit_type_arguments()?;
        let annotations = self.annotations(true)?;
        let primitive = self.tag().is_primitive();
        let ty = if primitive {
            let ty = self.primitive();
            self.annotated(annotations, ty)
        } else {
            self.created_name(annotations, enclosing.is_some())?
        };
        let array = matches!(self.tag(), Tag::LeftBracket | Tag::At);
        if array && enclosing.is_none() && type_args.is_empty() {
            if matches!(&self.ast[ty].data, Data::ParameterizedType { args, .. } if args.is_empty())
            {
                return self.fail("cannot create an array with '<>'");
            }
            return self.with_lambdas_refused(false, |parser| parser.new_array(start, ty));
        }
        if primitive {
            let message = format!("expected '[', found {}", self.found());
            return self.fail(&message);
        }
        let args = self.arguments()?;
        let body = if self.tag() == Tag::LeftBrace {
            Some(self.anonymous_body()?)
        } else {
            None
        };
        Ok(self.node(
            start,
            Data::NewClass {
                enclosing,
                type_args,
                ty,
                args,
                body,
            },
        ))
    }

    fn created_name(&mut self, annotations: Vec<Id>, simple: bool) -> Parse<Id> {
        let name = self.ident()?;
        let mut ty = self.annotated(annotations, name);
        loop {
            if self.tag() == Tag::LESS {
                let start = self.start_of(ty);
                if self.peek(1) == Tag::GREATER {
                    self.advance();
                    self.advance();
                    let args = Vec::new();
                    return Ok(self.node(start, Data::ParameterizedType { ty, args }));
                }
                let args = self.type_arguments()?;
                ty = self.node(start, Data::ParameterizedType { ty, args });
            }
            if simple || !self.eat(Tag::Dot) {
                return Ok(ty);
            }
            let annotations = self.annotations(true)?;
            let selected = self.select_name(ty)?;
            ty = self.annotated(annotations, selected);
        }
    }

    fn new_array(&mut self, start: u32, element: Id) -> Parse<Id> {
        let first = self.annotations(true)?;
        self.expect(Tag::LeftBracket)?;
        if self.eat(Tag::RightBracket) {
            let ty = self.dimensions(element)?;
            if self.tag() != Tag::LeftBrace {
                return self.fail("array dimension missing");
            }
            return self.array_initializer(start, Some(ty), first);
        }
        let mut dimensions = vec![self.expression()?];
        let mut dim_annotations = vec![first];
        self.expect(Tag::RightBracket)?;
        while matches!(self.tag(), Tag::LeftBracket | Tag::At) && !self.starts_dimension() {
            dim_annotations.push(self.annotations(true)?);
            self.expect(Tag::LeftBracket)?;
            dimensions.push(self.expression()?);
            self.expect(Tag::RightBracket)?;
        }
        let ty = self.dimensions(element)?;
        if self.tag() == Tag::LeftBracket {
            return self.fail("expected no dimension after '[]'");
        }
        if self.tag() == Tag::LeftBrace {
            return self.fail(
                "array creation with both dimension expression and initialization is illegal",
            );
        }
        Ok(self.node(
            start,
            Data::NewArray {
                ty: Some(ty),
                dimensions,
                annotations: Vec::new(),
                dim_annotations,
                initializers: None,
            },
        ))
    }

    pub fn array_initializer(
        &mut self,
        start: u32,
        ty: Option<Id>,
        annotations: Vec<Id>,
    ) -> Parse<Id> {
        let initializers = self.braced(Self::variable_initializer)?;
        Ok(self.node(
            start,
            Data::NewArray {
                ty,
                dimensions: Vec::new(),
                annotations,
                dim_annotations: Vec::new(),
                initializers: Some(initializers),
            },
        ))
    }

    pub fn braced(&mut self, element: fn(&mut Self) -> Parse<Id>) -> Parse<Vec<Id>> {
        self.expect(Tag::LeftBrace)?;
        let mut elements = Vec::new();
        if !self.eat(Tag::Comma) {
            while self.tag() != Tag::RightBrace {
                elements.push(self.nested(element)?);
                if !self.eat(Tag::Comma) {
                    break;
                }
            }
        }
        self.expect(Tag::RightBrace)?;
        Ok(elements)
    }

    pub fn variable_initializer(&mut self) -> Parse<Id> {
        if self.tag() == Tag::LeftBrace {
            self.array_initializer(self.start(), None, Vec::new())
        } else {
            self.expression()
        }
    }

    fn inferred_parameter(&mut self) -> Id {
        let start = self.start();
        let name = self.text();
        let modifiers = self.ast.push(
            start,
            start,
            Data::Modifiers {
                flags: Flags::default(),
                annotations: Vec::new(),
            },
        );
        self.advance();
        self.node(
            start,
            Data::Variable(Box::new(Variable {
                modifiers,
                name,
                ty: None,
                is_var: false,
                receiver_name: None,
                init: None,
                enum_constant: false,
                doc: None,
            })),
        )
    }

    fn explicit_lambda(&mut self) -> Parse<Id> {
        let start = self.start();
        self.advance();
        let mut params = Vec::new();
        if self.eat(Tag::RightParen) {
            return self.lambda(start, params);
        }
        if self.starts_lone_generic_array(self.at) {
            return self.fail("expected ')' or ',' after the parameter name");
        }
        let inferred = self.tag().is_name() && matches!(self.peek(1), Tag::Comma | Tag::RightParen);
        loop {
            if inferred {
                if !self.tag().is_name() || !matches!(self.peek(1), Tag::Comma | Tag::RightParen) {
                    return self.fail_at(start, "invalid lambda parameter declaration");
                }
                params.push(self.inferred_parameter());
            } else {
                params.push(self.lambda_parameter()?);
            }
            if !self.eat(Tag::Comma) {
                break;
            }
        }
        self.expect(Tag::RightParen)?;
        self.check_lambda_parameters(start, &params)?;
        self.lambda(start, params)
    }

    fn check_lambda_parameters(&mut self, start: u32, params: &[Id]) -> Parse<()> {
        let inferred = params
            .iter()
            .filter(|&&id| matches!(&self.ast[id].data, Data::Variable(v) if v.is_var))
            .count();
        if inferred != 0 && inferred != params.len() {
            return self.fail_at(start, "invalid lambda parameter declaration");
        }
        Ok(())
    }

    fn lambda(&mut self, start: u32, params: Vec<Id>) -> Parse<Id> {
        self.expect(Tag::Arrow)?;
        let body = if self.tag() == Tag::LeftBrace {
            self.nested(Self::block)?
        } else {
            self.expression()?
        };
        Ok(self.node(start, Data::Lambda { params, body }))
    }
}
