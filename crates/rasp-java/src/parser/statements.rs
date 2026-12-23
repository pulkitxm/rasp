use super::tag::Tag;
use super::{Parse, Parser};
use crate::ast::{BinaryOp, Data, Id, UnaryOp};
use crate::token::Keyword;

impl<'s> Parser<'s, '_> {
    pub(super) fn block(&mut self) -> Parse<Id> {
        let start = self.start();
        self.block_from(start, false)
    }

    pub(super) fn block_from(&mut self, start: u32, is_static: bool) -> Parse<Id> {
        self.expect(Tag::LeftBrace)?;
        let statements = self.with_lambdas_refused(false, Self::block_statements)?;
        self.expect(Tag::RightBrace)?;
        Ok(self.node(
            start,
            Data::Block {
                is_static,
                statements,
            },
        ))
    }

    fn block_statements(&mut self) -> Parse<Vec<Id>> {
        let mut statements = Vec::new();
        while !matches!(
            self.tag(),
            Tag::RightBrace | Tag::Eof | Tag::Key(Keyword::Case | Keyword::Default)
        ) {
            self.nested(|parser| parser.block_statement(&mut statements))?;
        }
        Ok(statements)
    }

    fn block_statement(&mut self, statements: &mut Vec<Id>) -> Parse<()> {
        match self.tag() {
            Tag::Key(Keyword::Final | Keyword::Abstract | Keyword::Strictfp) | Tag::At => {
                self.modified_declaration(statements)
            }
            Tag::Key(Keyword::Class | Keyword::Interface | Keyword::Enum) => {
                statements.push(self.local_class()?);
                Ok(())
            }
            Tag::Identifier if self.starts_record(self.at) => {
                statements.push(self.local_class()?);
                Ok(())
            }
            Tag::Identifier if self.starts_sealed_class() => {
                self.fail("sealed or non-sealed local classes are not allowed")
            }
            Tag::Identifier
                if !self.starts_yield()
                    && self.peek(1) != Tag::LeftParen
                    && self.starts_variable(self.at) =>
            {
                let modifiers = self.empty_modifiers();
                self.local_variables(modifiers, statements)
            }
            tag if tag.is_primitive() && self.starts_variable(self.at) => {
                let modifiers = self.empty_modifiers();
                self.local_variables(modifiers, statements)
            }
            _ => {
                statements.push(self.statement()?);
                Ok(())
            }
        }
    }

    fn starts_sealed_class(&self) -> bool {
        let after = if self.word("sealed") {
            self.at + 1
        } else if self.starts_non_sealed(self.at) {
            self.at + 3
        } else {
            return false;
        };
        matches!(
            self.tag_at(after),
            Tag::Key(Keyword::Class | Keyword::Interface | Keyword::Abstract | Keyword::Strictfp)
        )
    }

    fn modified_declaration(&mut self, statements: &mut Vec<Id>) -> Parse<()> {
        let at = self.at;
        let modifiers = self.modifiers()?;
        if self.starts_class() {
            statements.push(self.class_declaration(modifiers, None)?);
            return Ok(());
        }
        if !matches!(self.tag_at(at), Tag::Key(Keyword::Final) | Tag::At) {
            return self.fail("expected a class, interface, enum or record");
        }
        self.local_variables(modifiers, statements)
    }

    fn local_class(&mut self) -> Parse<Id> {
        let at = self.at;
        let modifiers = self.empty_modifiers();
        self.class_declaration(modifiers, Some(at))
    }

    fn local_variables(&mut self, modifiers: Id, statements: &mut Vec<Id>) -> Parse<()> {
        self.variable_declarators(modifiers, statements)?;
        self.expect(Tag::Semicolon)?;
        if let Some(&last) = statements.last() {
            self.extend(last);
        }
        Ok(())
    }

    fn starts_yield(&self) -> bool {
        if !self.word("yield") {
            return false;
        }
        match self.peek(1) {
            Tag::Binary(BinaryOp::Plus | BinaryOp::Minus)
            | Tag::Not
            | Tag::Complement
            | Tag::Identifier
            | Tag::Underscore
            | Tag::LeftParen
            | Tag::Key(
                Keyword::This | Keyword::Super | Keyword::New | Keyword::Switch | Keyword::Void,
            ) => true,
            Tag::Increment | Tag::Decrement => self.peek(2) != Tag::Semicolon,
            tag => tag.is_literal() || tag.is_primitive(),
        }
    }

    pub(super) fn substatement(&mut self) -> Parse<Id> {
        let at = self.at;
        let mut statements = Vec::new();
        self.nested(|parser| parser.block_statement(&mut statements))?;
        let declares = |id: &Id| matches!(self.ast[*id].data, Data::Variable(_) | Data::Class(_));
        match statements.first() {
            Some(first) if !declares(first) => Ok(*first),
            _ => self.fail_at(self.tok(at).start, "declarations are not allowed here"),
        }
    }

    fn condition(&mut self) -> Parse<Id> {
        let start = self.start();
        self.expect(Tag::LeftParen)?;
        let expr = self.expression()?;
        self.expect(Tag::RightParen)?;
        Ok(self.node(start, Data::Parenthesized { expr }))
    }

    fn statement(&mut self) -> Parse<Id> {
        let start = self.start();
        match self.tag() {
            Tag::LeftBrace => self.block(),
            Tag::Semicolon => {
                self.advance();
                Ok(self.node(start, Data::EmptyStatement))
            }
            Tag::Identifier if self.peek(1) == Tag::Colon => {
                let label = self.identifier()?;
                self.advance();
                let body = self.substatement()?;
                Ok(self.node(start, Data::Labeled { label, body }))
            }
            Tag::Identifier if self.starts_yield() => self.yield_statement(),
            Tag::Key(keyword) => self.keyword_statement(keyword),
            _ => self.expression_statement(),
        }
    }

    fn yield_statement(&mut self) -> Parse<Id> {
        let start = self.start();
        self.advance();
        let expr = self.expression()?;
        self.expect(Tag::Semicolon)?;
        Ok(self.node(start, Data::Yield { expr }))
    }

    fn expression_statement(&mut self) -> Parse<Id> {
        let expr = self.statement_expression()?;
        self.expect(Tag::Semicolon)?;
        self.extend(expr);
        Ok(expr)
    }

    pub(super) fn statement_expression(&mut self) -> Parse<Id> {
        let expr = self.expression()?;
        if self.assigns_to_type(expr) {
            return self.fail_at(self.start_of(expr), "not a statement");
        }
        self.as_statement(expr)
    }

    fn assigns_to_type(&self, expr: Id) -> bool {
        let (Data::Assignment { target, .. } | Data::CompoundAssignment { target, .. }) =
            self.ast[expr].data
        else {
            return false;
        };
        let mut current = target;
        while let Data::Binary {
            op: BinaryOp::Less,
            left,
            ..
        } = self.ast[current].data
        {
            current = left;
        }
        current != target && self.is_name_path(current)
    }

    fn as_statement(&mut self, expr: Id) -> Parse<Id> {
        let start = self.start_of(expr);
        let effective = match &self.ast[expr].data {
            Data::Assignment { .. }
            | Data::CompoundAssignment { .. }
            | Data::MethodInvocation { .. }
            | Data::NewClass { .. } => true,
            Data::Unary { op, .. } => matches!(
                op,
                UnaryOp::PreIncrement
                    | UnaryOp::PreDecrement
                    | UnaryOp::PostIncrement
                    | UnaryOp::PostDecrement
            ),
            _ => false,
        };
        if !effective {
            return self.fail_at(start, "not a statement");
        }
        Ok(self.node(start, Data::ExpressionStatement { expr }))
    }

    fn keyword_statement(&mut self, keyword: Keyword) -> Parse<Id> {
        let start = self.start();
        match keyword {
            Keyword::If => self.if_statement(),
            Keyword::While => {
                self.advance();
                let condition = self.condition()?;
                let body = self.substatement()?;
                Ok(self.node(start, Data::While { condition, body }))
            }
            Keyword::Do => {
                self.advance();
                let body = self.substatement()?;
                self.expect(Tag::Key(Keyword::While))?;
                let condition = self.condition()?;
                self.expect(Tag::Semicolon)?;
                Ok(self.node(start, Data::DoWhile { body, condition }))
            }
            Keyword::For => self.for_statement(),
            Keyword::Switch => {
                self.advance();
                let selector = self.condition()?;
                let cases = self.switch_body(false)?;
                Ok(self.node(start, Data::Switch { selector, cases }))
            }
            Keyword::Synchronized => {
                self.advance();
                let expr = self.condition()?;
                let block = self.block()?;
                Ok(self.node(start, Data::Synchronized { expr, block }))
            }
            Keyword::Try => self.try_statement(),
            Keyword::Return => {
                self.advance();
                let expr = if self.tag() == Tag::Semicolon {
                    None
                } else {
                    Some(self.expression()?)
                };
                self.expect(Tag::Semicolon)?;
                Ok(self.node(start, Data::Return { expr }))
            }
            Keyword::Throw => {
                self.advance();
                let expr = self.expression()?;
                self.expect(Tag::Semicolon)?;
                Ok(self.node(start, Data::Throw { expr }))
            }
            Keyword::Break => {
                let label = self.jump()?;
                Ok(self.node(start, Data::Break { label }))
            }
            Keyword::Continue => {
                let label = self.jump()?;
                Ok(self.node(start, Data::Continue { label }))
            }
            Keyword::Assert => {
                self.advance();
                let condition = self.expression()?;
                let detail = if self.eat(Tag::Colon) {
                    Some(self.expression()?)
                } else {
                    None
                };
                self.expect(Tag::Semicolon)?;
                Ok(self.node(start, Data::Assert { condition, detail }))
            }
            Keyword::Else => self.fail("'else' without 'if'"),
            Keyword::Catch => self.fail("'catch' without 'try'"),
            Keyword::Finally => self.fail("'finally' without 'try'"),
            Keyword::Case | Keyword::Default => self.fail("a case label outside of a switch"),
            _ => self.expression_statement(),
        }
    }

    fn jump(&mut self) -> Parse<Option<&'s str>> {
        self.advance();
        let label = if self.tag() == Tag::Semicolon {
            None
        } else {
            Some(self.identifier()?)
        };
        self.expect(Tag::Semicolon)?;
        Ok(label)
    }

    fn if_statement(&mut self) -> Parse<Id> {
        let mut branches = Vec::new();
        let mut otherwise = None;
        while self.tag() == Tag::Key(Keyword::If) {
            let start = self.start();
            self.advance();
            let condition = self.condition()?;
            let then = self.substatement()?;
            branches.push((start, condition, then));
            if !self.eat(Tag::Key(Keyword::Else)) {
                break;
            }
            if self.tag() != Tag::Key(Keyword::If) {
                otherwise = Some(self.substatement()?);
                break;
            }
        }
        while let Some((start, condition, then)) = branches.pop() {
            otherwise = Some(self.node(
                start,
                Data::If {
                    condition,
                    then,
                    otherwise,
                },
            ));
        }
        match otherwise {
            Some(statement) => Ok(statement),
            None => self.fail("expected 'if'"),
        }
    }

    fn for_statement(&mut self) -> Parse<Id> {
        let start = self.start();
        self.advance();
        self.expect(Tag::LeftParen)?;
        let mut init = Vec::new();
        if self.tag() != Tag::Semicolon {
            if self.starts_for_variable() {
                let modifiers = self.modifiers()?;
                self.require_only_final(modifiers)?;
                self.variable_declarators(modifiers, &mut init)?;
                if self.tag() == Tag::Colon
                    && let [variable] = *init.as_slice()
                    && !self.has_initializer(variable)
                {
                    return self.for_each(start, variable);
                }
            } else {
                self.statement_expressions(&mut init)?;
            }
        }
        self.expect(Tag::Semicolon)?;
        let condition = if self.tag() == Tag::Semicolon {
            None
        } else {
            Some(self.expression()?)
        };
        self.expect(Tag::Semicolon)?;
        let mut update = Vec::new();
        if self.tag() != Tag::RightParen {
            self.statement_expressions(&mut update)?;
        }
        self.expect(Tag::RightParen)?;
        let body = self.substatement()?;
        Ok(self.node(
            start,
            Data::For {
                init,
                condition,
                update,
                body,
            },
        ))
    }

    fn starts_for_variable(&self) -> bool {
        matches!(self.tag(), Tag::Key(Keyword::Final) | Tag::At) || self.starts_variable(self.at)
    }

    fn has_initializer(&self, variable: Id) -> bool {
        matches!(&self.ast[variable].data, Data::Variable(v) if v.init.is_some())
    }

    fn for_each(&mut self, start: u32, variable: Id) -> Parse<Id> {
        self.expect(Tag::Colon)?;
        let expr = self.expression()?;
        self.expect(Tag::RightParen)?;
        let body = self.substatement()?;
        Ok(self.node(
            start,
            Data::ForEach {
                variable,
                expr,
                body,
            },
        ))
    }

    fn statement_expressions(&mut self, statements: &mut Vec<Id>) -> Parse<()> {
        loop {
            statements.push(self.statement_expression()?);
            if !self.eat(Tag::Comma) {
                return Ok(());
            }
        }
    }

    fn try_statement(&mut self) -> Parse<Id> {
        let start = self.start();
        self.advance();
        let mut resources = Vec::new();
        if self.eat(Tag::LeftParen) {
            loop {
                let resource = self.resource()?;
                resources.push(resource);
                if !self.eat(Tag::Semicolon) {
                    break;
                }
                self.extend(resource);
                if self.tag() == Tag::RightParen {
                    break;
                }
            }
            self.expect(Tag::RightParen)?;
        }
        let block = self.block()?;
        let mut catches = Vec::new();
        while self.tag() == Tag::Key(Keyword::Catch) {
            catches.push(self.catch()?);
        }
        let finally = if self.eat(Tag::Key(Keyword::Finally)) {
            Some(self.block()?)
        } else {
            None
        };
        if resources.is_empty() && catches.is_empty() && finally.is_none() {
            return self.fail_at(
                start,
                "'try' without 'catch', 'finally' or resource declarations",
            );
        }
        Ok(self.node(
            start,
            Data::Try {
                resources,
                block,
                catches,
                finally,
            },
        ))
    }

    fn resource(&mut self) -> Parse<Id> {
        if self.starts_for_variable() {
            let modifiers = self.modifiers()?;
            self.require_only_final(modifiers)?;
            return self.resource_variable(modifiers);
        }
        let expr = self.expression()?;
        if matches!(
            self.ast[expr].data,
            Data::Identifier { .. } | Data::MemberSelect { .. }
        ) {
            return Ok(expr);
        }
        self.fail_at(
            self.start_of(expr),
            "the try-with-resources resource must be a variable declaration or a variable",
        )
    }

    fn catch(&mut self) -> Parse<Id> {
        let start = self.start();
        self.advance();
        self.expect(Tag::LeftParen)?;
        let param = self.catch_parameter()?;
        self.expect(Tag::RightParen)?;
        let block = self.block()?;
        Ok(self.node(start, Data::Catch { param, block }))
    }

    pub(super) fn switch_expression(&mut self) -> Parse<Id> {
        let start = self.start();
        self.advance();
        let selector = self.condition()?;
        let cases = self.with_lambdas_refused(false, |parser| parser.switch_body(true))?;
        Ok(self.node(start, Data::SwitchExpression { selector, cases }))
    }

    fn switch_body(&mut self, expression: bool) -> Parse<Vec<Id>> {
        self.expect(Tag::LeftBrace)?;
        let mut cases = Vec::new();
        while self.tag() != Tag::RightBrace {
            cases.push(self.nested(|parser| parser.case(expression))?);
        }
        self.advance();
        Ok(cases)
    }

    fn case(&mut self, expression: bool) -> Parse<Id> {
        let start = self.start();
        let mut labels = Vec::new();
        let mut guard = None;
        if self.eat(Tag::Key(Keyword::Default)) {
            labels.push(self.node(start, Data::DefaultCaseLabel));
        } else {
            self.expect_case()?;
            self.case_labels(&mut labels)?;
            guard = self.guard(&labels)?;
        }
        let rule = self.eat(Tag::Arrow);
        if !rule && !self.eat(Tag::Colon) {
            let message = format!("expected ':' or '->', found {}", self.found());
            return self.fail(&message);
        }
        let case_end = self.previous_end;
        let (statements, body) = if rule {
            (Vec::new(), Some(self.rule_body(expression)?))
        } else {
            (self.block_statements()?, None)
        };
        let end = if rule || !statements.is_empty() {
            self.previous_end
        } else {
            case_end
        };
        Ok(self.ast.push(
            start,
            end,
            Data::Case {
                labels,
                guard,
                rule,
                statements,
                body,
            },
        ))
    }

    fn expect_case(&mut self) -> Parse<()> {
        if self.eat(Tag::Key(Keyword::Case)) {
            return Ok(());
        }
        let message = format!("expected 'case', 'default' or '}}', found {}", self.found());
        self.fail(&message)
    }

    fn case_labels(&mut self, labels: &mut Vec<Id>) -> Parse<()> {
        loop {
            if self.tag() == Tag::Key(Keyword::Default) {
                let after_null = matches!(*labels.as_slice(), [first] if self.is_null_label(first));
                if !after_null {
                    return self.fail("a default label is not allowed here");
                }
                let start = self.start();
                self.advance();
                labels.push(self.node(start, Data::DefaultCaseLabel));
            } else {
                labels.push(self.case_label()?);
            }
            if !self.eat(Tag::Comma) {
                return Ok(());
            }
        }
    }

    fn is_null_label(&self, label: Id) -> bool {
        let Data::ConstantCaseLabel { expr } = self.ast[label].data else {
            return false;
        };
        matches!(
            self.ast[expr].data,
            Data::Literal {
                kind: crate::ast::LiteralKind::Null
            }
        )
    }

    fn guard(&mut self, labels: &[Id]) -> Parse<Option<Id>> {
        if !self.word("when") {
            return Ok(None);
        }
        let patterned = labels
            .last()
            .is_some_and(|&id| matches!(self.ast[id].data, Data::PatternCaseLabel { .. }));
        if !patterned {
            return self.fail("guards are only allowed after a pattern");
        }
        self.advance();
        self.with_lambdas_refused(true, Self::expression).map(Some)
    }

    fn rule_body(&mut self, expression: bool) -> Parse<Id> {
        match self.tag() {
            Tag::LeftBrace => self.nested(Self::block),
            Tag::Key(Keyword::Throw) => self.keyword_statement(Keyword::Throw),
            _ if expression => {
                let value = self.expression()?;
                self.expect(Tag::Semicolon)?;
                Ok(value)
            }
            _ => self.expression_statement(),
        }
    }
}
