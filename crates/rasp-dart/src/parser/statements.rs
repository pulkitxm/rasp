use super::functions::{BodyUse, ParameterOwner};
use super::kinds::{is_identifier, is_word, starts_function_body};
use super::lookahead::{Place, TypeShape};
use super::patterns::PatternUse;
use super::speculation::Trial;
use super::{LoopState, Parser};
use crate::Result;
use crate::ast::{
    AssertStatement, BreakStatement, CatchClause, CatchClauseParameter, ContinueStatement,
    DeclaredIdentifier, DoStatement, EmptyStatement, ExpressionStatement,
    ForEachPartsWithDeclaration, ForEachPartsWithIdentifier, ForEachPartsWithPattern,
    ForPartsWithDeclarations, ForPartsWithExpression, ForPartsWithPattern, ForStatement,
    FunctionDeclaration, FunctionDeclarationStatement, FunctionExpression, IfStatement, Label,
    LabelReference, LabeledStatement, Node, NodeId, NodeList, PatternVariableDeclaration,
    PatternVariableDeclarationStatement, RethrowExpression, ReturnStatement, SwitchCase,
    SwitchDefault, SwitchPatternCase, SwitchStatement, TryStatement, VariableDeclaration,
    VariableDeclarationList, VariableDeclarationStatement, WhileStatement, YieldStatement,
};
use crate::token::{TokenId, TokenKind};

enum Local {
    Expression,
    Pattern(TokenId),
    Function(NodeId),
    Variables(Variables),
}

struct Variables {
    late_keyword: Option<TokenId>,
    keyword: Option<TokenId>,
    ty: Option<NodeId>,
}

struct LocalStart {
    metadata: NodeList,
    late_keyword: Option<TokenId>,
    keyword: Option<TokenId>,
    decorated: bool,
    in_loop: bool,
}

struct LoopRest {
    left_separator: TokenId,
    condition: Option<NodeId>,
    right_separator: TokenId,
    updaters: NodeList,
}

impl Parser {
    pub(super) fn statement(&mut self) -> Result<NodeId> {
        self.nested(Self::any_statement)
    }

    fn any_statement(&mut self) -> Result<NodeId> {
        use TokenKind as T;
        match self.kind() {
            T::Identifier if self.next_kind() != T::Colon => self.expression_or_declaration(),
            T::OpenBrace => {
                let after = self.after_group(self.cursor);
                if self.features.patterns && self.kind_of(after) == T::Eq {
                    return self.expression_statement();
                }
                self.block()
            }
            T::KwReturn => self.return_statement(),
            T::KwIf => self.if_statement(),
            T::KwFor => self.for_statement(None),
            T::KwAwait => self.await_statement(),
            T::KwYield => self.yield_statement(),
            T::KwRethrow => self.rethrow_statement(),
            T::KwWhile => self.while_statement(),
            T::KwDo => self.do_statement(),
            T::KwTry => self.try_statement(),
            T::KwSwitch => self.switch_statement(),
            T::KwBreak => self.break_statement(),
            T::KwContinue => self.continue_statement(),
            T::KwAssert => self.assert_statement(),
            T::Semicolon => {
                let semicolon = self.bump();
                Ok(self.add(EmptyStatement { semicolon }))
            }
            T::KwConst => self.const_statement(),
            T::KwSet if is_identifier(self.next_kind()) => self.unexpected(),
            kind if is_identifier(kind) && self.next_kind() == T::Colon => self.labeled_statement(),
            _ => self.expression_or_declaration(),
        }
    }

    fn expression_statement(&mut self) -> Result<NodeId> {
        let start = self.cursor;
        let expression = self.value()?;
        if let Node::AssignmentExpression(assignment) = self.ast.node(expression)
            && self.starts_with_dot_shorthand(assignment.left_hand_side)
        {
            return self.fail_at(start, "illegal assignment to non-assignable expression");
        }
        let semicolon = Some(self.semicolon()?);
        Ok(self.add(ExpressionStatement {
            expression,
            semicolon,
        }))
    }

    fn return_statement(&mut self) -> Result<NodeId> {
        let return_keyword = self.bump();
        let expression = if self.at(TokenKind::Semicolon) {
            None
        } else {
            Some(self.expression()?)
        };
        let semicolon = self.semicolon()?;
        Ok(self.add(ReturnStatement {
            return_keyword,
            expression,
            semicolon,
        }))
    }

    fn await_statement(&mut self) -> Result<NodeId> {
        if self.next_kind() == TokenKind::KwFor {
            let await_keyword = Some(self.bump());
            return self.for_statement(await_keyword);
        }
        if self.is_plain_sync() && !self.looks_like_await_or_yield_statement() {
            if self.next_kind() == TokenKind::Colon {
                return self.labeled_statement();
            }
            return self.expression_or_declaration();
        }
        self.expression_statement()
    }

    fn yield_statement(&mut self) -> Result<NodeId> {
        if self.is_plain_sync() {
            if self.next_kind() == TokenKind::Colon {
                return self.labeled_statement();
            }
            if !self.looks_like_await_or_yield_statement() {
                return self.expression_or_declaration();
            }
        }
        let yield_keyword = self.bump();
        let star = self.eat(TokenKind::Star);
        let expression = self.expression()?;
        let semicolon = self.semicolon()?;
        Ok(self.add(YieldStatement {
            yield_keyword,
            star,
            expression,
            semicolon,
        }))
    }

    fn rethrow_statement(&mut self) -> Result<NodeId> {
        let rethrow_keyword = self.bump();
        let semicolon = Some(self.semicolon()?);
        let expression = self.add(RethrowExpression { rethrow_keyword });
        Ok(self.add(ExpressionStatement {
            expression,
            semicolon,
        }))
    }

    fn if_statement(&mut self) -> Result<NodeId> {
        let if_keyword = self.bump();
        let condition = self.condition(true)?;
        let then_statement = self.statement()?;
        let else_keyword = self.eat(TokenKind::KwElse);
        let else_statement = match else_keyword {
            Some(_) => Some(self.statement()?),
            None => None,
        };
        Ok(self.add(IfStatement {
            if_keyword,
            left_parenthesis: condition.left_parenthesis,
            expression: condition.expression,
            case_clause: condition.case_clause,
            right_parenthesis: condition.right_parenthesis,
            then_statement,
            else_keyword,
            else_statement,
        }))
    }

    fn loop_body(&mut self) -> Result<NodeId> {
        let before = std::mem::replace(&mut self.loop_state, LoopState::InLoop);
        let body = self.statement()?;
        self.loop_state = before;
        Ok(body)
    }

    fn while_statement(&mut self) -> Result<NodeId> {
        let while_keyword = self.bump();
        let condition = self.condition(false)?;
        let body = self.loop_body()?;
        Ok(self.add(WhileStatement {
            while_keyword,
            left_parenthesis: condition.left_parenthesis,
            condition: condition.expression,
            right_parenthesis: condition.right_parenthesis,
            body,
        }))
    }

    fn do_statement(&mut self) -> Result<NodeId> {
        let do_keyword = self.bump();
        let body = self.loop_body()?;
        let while_keyword = self.expect(TokenKind::KwWhile)?;
        let condition = self.condition(false)?;
        let semicolon = self.semicolon()?;
        Ok(self.add(DoStatement {
            do_keyword,
            body,
            while_keyword,
            left_parenthesis: condition.left_parenthesis,
            condition: condition.expression,
            right_parenthesis: condition.right_parenthesis,
            semicolon,
        }))
    }

    fn assert_statement(&mut self) -> Result<NodeId> {
        let assert_keyword = self.bump();
        let arguments = self.assert_arguments()?;
        let semicolon = self.semicolon()?;
        Ok(self.add(AssertStatement {
            assert_keyword,
            left_parenthesis: arguments.left_parenthesis,
            condition: arguments.condition,
            comma: arguments.comma,
            message: arguments.message,
            right_parenthesis: arguments.right_parenthesis,
            semicolon,
        }))
    }

    fn label_reference(&mut self) -> Result<Option<NodeId>> {
        if !self.is_identifier() {
            return Ok(None);
        }
        let name = self.scoped_name()?;
        Ok(Some(self.add(LabelReference { name })))
    }

    fn break_statement(&mut self) -> Result<NodeId> {
        let break_keyword = self.bump();
        let label = self.label_reference()?;
        if label.is_none() && self.loop_state == LoopState::Outside {
            return self.fail_at(
                break_keyword,
                "a break statement can't be used outside of a loop or switch statement",
            );
        }
        let semicolon = self.semicolon()?;
        Ok(self.add(BreakStatement {
            break_keyword,
            label,
            semicolon,
        }))
    }

    fn continue_statement(&mut self) -> Result<NodeId> {
        let continue_keyword = self.bump();
        let label = self.label_reference()?;
        let allowed = match self.loop_state {
            LoopState::InLoop => true,
            LoopState::InSwitchCase => label.is_some(),
            LoopState::Outside => false,
        };
        if !allowed {
            return self.fail_at(
                continue_keyword,
                "a continue statement can't be used outside of a loop",
            );
        }
        let semicolon = self.semicolon()?;
        Ok(self.add(ContinueStatement {
            continue_keyword,
            label,
            semicolon,
        }))
    }

    fn labels(&mut self) -> Result<NodeList> {
        let mark = self.mark();
        while self.is_identifier() && self.next_kind() == TokenKind::Colon {
            let name = self.scoped_name()?;
            let colon = self.bump();
            let label = self.add(Label { name, colon });
            self.stack.push(label);
        }
        Ok(self.finish_list(mark))
    }

    fn labeled_statement(&mut self) -> Result<NodeId> {
        let labels = self.labels()?;
        let statement = self.statement()?;
        Ok(self.add(LabeledStatement { labels, statement }))
    }

    fn try_statement(&mut self) -> Result<NodeId> {
        let try_keyword = self.bump();
        let body = self.block()?;
        let mark = self.mark();
        while matches!(self.kind(), TokenKind::KwOn | TokenKind::KwCatch) {
            let clause = self.catch_clause()?;
            self.stack.push(clause);
        }
        let caught = self.mark() > mark;
        let catch_clauses = self.finish_list(mark);
        let finally_keyword = self.eat(TokenKind::KwFinally);
        let finally_block = match finally_keyword {
            Some(_) => Some(self.block()?),
            None if caught => None,
            None => {
                return self.fail_at(
                    try_keyword,
                    "a try block must be followed by an 'on', 'catch', or 'finally' clause",
                );
            }
        };
        Ok(self.add(TryStatement {
            try_keyword,
            body,
            catch_clauses,
            finally_keyword,
            finally_block,
        }))
    }

    fn catch_parameter(&mut self) -> Result<NodeId> {
        let name = self.scoped_name()?;
        Ok(self.add(CatchClauseParameter { name }))
    }

    fn catch_clause(&mut self) -> Result<NodeId> {
        let on_keyword = self.eat(TokenKind::KwOn);
        let exception_type = match on_keyword {
            Some(_) => Some(self.required_type()?),
            None => None,
        };
        let mut clause = CatchClause {
            on_keyword,
            exception_type,
            catch_keyword: self.eat(TokenKind::KwCatch),
            left_parenthesis: None,
            exception_parameter: None,
            comma: None,
            stack_trace_parameter: None,
            right_parenthesis: None,
            body: NodeId::new(0),
        };
        if clause.catch_keyword.is_some() {
            clause.left_parenthesis = Some(self.expect(TokenKind::OpenParen)?);
            clause.exception_parameter = Some(self.catch_parameter()?);
            clause.comma = self.eat(TokenKind::Comma);
            if clause.comma.is_some() {
                clause.stack_trace_parameter = Some(self.catch_parameter()?);
            }
            clause.right_parenthesis = Some(self.expect(TokenKind::CloseParen)?);
        }
        clause.body = self.block()?;
        Ok(self.add(clause))
    }

    fn switch_statement(&mut self) -> Result<NodeId> {
        let switch_keyword = self.bump();
        let condition = self.condition(false)?;
        let left_bracket = self.expect(TokenKind::OpenBrace)?;
        let before = self.loop_state;
        if before == LoopState::Outside {
            self.loop_state = LoopState::InSwitchCase;
        }
        let mark = self.mark();
        let mut has_default = false;
        while !self.at(TokenKind::CloseBrace) {
            let member = self.switch_member(&mut has_default)?;
            self.stack.push(member);
        }
        self.loop_state = before;
        let right_bracket = self.bump();
        let members = self.finish_list(mark);
        Ok(self.add(SwitchStatement {
            switch_keyword,
            left_parenthesis: condition.left_parenthesis,
            expression: condition.expression,
            right_parenthesis: condition.right_parenthesis,
            left_bracket,
            members,
            right_bracket,
        }))
    }

    fn switch_member(&mut self, has_default: &mut bool) -> Result<NodeId> {
        let labels = self.labels()?;
        if !matches!(self.kind(), TokenKind::KwCase | TokenKind::KwDefault) {
            return self.fail("expected to find 'case'");
        }
        if *has_default {
            return self.fail("the 'default' case must be the only one and the last one");
        }
        let keyword = self.bump();
        if self.kind_of(keyword) == TokenKind::KwDefault {
            *has_default = true;
            let colon = self.expect(TokenKind::Colon)?;
            let statements = self.switch_statements()?;
            return Ok(self.add(SwitchDefault {
                labels,
                keyword,
                colon,
                statements,
            }));
        }
        if self.features.patterns {
            let guarded_pattern = self.guarded_pattern()?;
            let colon = self.expect(TokenKind::Colon)?;
            let statements = self.switch_statements()?;
            return Ok(self.add(SwitchPatternCase {
                labels,
                keyword,
                guarded_pattern,
                colon,
                statements,
            }));
        }
        let expression = self.expression()?;
        if self.at(TokenKind::KwWhen) {
            return self.unsupported(self.cursor, "a guard needs language version 3.0 or later");
        }
        let colon = self.expect(TokenKind::Colon)?;
        let statements = self.switch_statements()?;
        Ok(self.add(SwitchCase {
            labels,
            keyword,
            expression,
            colon,
            statements,
        }))
    }

    fn at_switch_member(&self) -> bool {
        let mut token = self.cursor;
        while is_identifier(self.kind_of(token)) && self.kind_after(token) == TokenKind::Colon {
            token = self.next_of(self.next_of(token));
        }
        matches!(
            self.kind_of(token),
            TokenKind::KwCase | TokenKind::KwDefault
        )
    }

    fn switch_statements(&mut self) -> Result<NodeList> {
        let mark = self.mark();
        while !self.at(TokenKind::CloseBrace) && !self.at_switch_member() {
            let statement = self.statement()?;
            self.stack.push(statement);
        }
        Ok(self.finish_list(mark))
    }

    fn const_statement(&mut self) -> Result<NodeId> {
        let after = self.next_of(self.cursor);
        if !self.is_modifier(after) {
            let shape = self.type_at(self.past(self.here()), false);
            let next = self.kind_after(after);
            let declares = shape.exists()
                || (is_identifier(self.kind_of(after))
                    && (is_word(next)
                        || matches!(
                            next,
                            TokenKind::Eq
                                | TokenKind::Semicolon
                                | TokenKind::Comma
                                | TokenKind::OpenBrace
                        )));
            if !declares {
                return self.expression_statement();
            }
        }
        self.expression_or_declaration()
    }

    fn expression_or_declaration(&mut self) -> Result<NodeId> {
        let metadata = self.metadata()?;
        match self.local(metadata, false)? {
            Local::Expression => self.expression_statement(),
            Local::Function(function_declaration) => Ok(self.add(FunctionDeclarationStatement {
                function_declaration,
            })),
            Local::Pattern(keyword) => {
                let declaration = self.pattern_declaration(metadata, keyword)?;
                let semicolon = self.semicolon()?;
                Ok(self.add(PatternVariableDeclarationStatement {
                    declaration,
                    semicolon,
                }))
            }
            Local::Variables(start) => {
                let variables = self.local_variables(metadata, &start)?;
                let semicolon = self.semicolon()?;
                Ok(self.add(VariableDeclarationStatement {
                    variables,
                    semicolon,
                }))
            }
        }
    }

    fn pattern_declaration(&mut self, metadata: NodeList, keyword: TokenId) -> Result<NodeId> {
        let pattern = self.pattern(PatternUse::Declaration)?;
        let equals = self.expect(TokenKind::Eq)?;
        let expression = self.expression()?;
        Ok(self.add(PatternVariableDeclaration {
            metadata,
            keyword,
            pattern,
            equals,
            expression,
        }))
    }

    fn local_variables(&mut self, metadata: NodeList, start: &Variables) -> Result<NodeId> {
        let mark = self.mark();
        loop {
            let name = self.scoped_name()?;
            self.variable(name)?;
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        let variables = self.finish_list(mark);
        Ok(self.add(VariableDeclarationList {
            metadata,
            late_keyword: start.late_keyword,
            keyword: start.keyword,
            ty: start.ty,
            variables,
        }))
    }

    pub(super) fn variable(&mut self, name: TokenId) -> Result<()> {
        let equals = self.eat(TokenKind::Eq);
        let initializer = match equals {
            Some(_) => Some(self.value()?),
            None => None,
        };
        let variable = self.add(VariableDeclaration {
            name,
            equals,
            initializer,
        });
        self.stack.push(variable);
        Ok(())
    }

    fn local(&mut self, metadata: NodeList, in_loop: bool) -> Result<Local> {
        use TokenKind as T;
        let decorated = !metadata.is_empty() || self.at_modifier();
        let modifiers = self.modifiers()?;
        self.refuse(
            &modifiers,
            &[
                T::KwAbstract,
                T::KwCovariant,
                T::KwExternal,
                T::KwRequired,
                T::KwStatic,
                T::KwAugment,
            ],
        )?;
        self.local_after_modifiers(&LocalStart {
            metadata,
            late_keyword: modifiers.get(T::KwLate),
            keyword: modifiers.variable_keyword(),
            decorated,
            in_loop,
        })
    }

    fn refuse_late(&self, start: &LocalStart) -> Result<()> {
        match start.late_keyword {
            Some(token) => self.refuse_modifier(token),
            None => Ok(()),
        }
    }

    fn declared_pattern_keyword(&self, start: &LocalStart) -> Option<TokenId> {
        let keyword = start.keyword?;
        if !self.features.patterns || self.kind_of(keyword) == TokenKind::KwConst {
            return None;
        }
        let end = self.outer_pattern_end(self.here())?;
        let after = self.kind_after(end);
        (after == TokenKind::Eq || (start.in_loop && after == TokenKind::KwIn)).then_some(keyword)
    }

    fn local_after_modifiers(&mut self, start: &LocalStart) -> Result<Local> {
        if let Some(keyword) = self.declared_pattern_keyword(start) {
            self.refuse_late(start)?;
            return Ok(Local::Pattern(keyword));
        }
        let shape = self.type_here(false);
        let name = shape.end;
        if start.in_loop {
            self.refuse_late(start)?;
        } else if self.looks_like_local_function(name) {
            if let Some(token) = start.keyword.or(start.late_keyword) {
                return self.refuse_modifier(token);
            }
            return Ok(Local::Function(self.local_function(start, &shape)?));
        }
        if !start.decorated && self.is_expression_after_all(&shape, start.in_loop)? {
            return Ok(Local::Expression);
        }
        if let Some(keyword) = start.keyword {
            if shape.exists() && self.kind_of(keyword) == TokenKind::KwVar {
                return self.fail_at(
                    keyword,
                    "variables can't be declared using both 'var' and a type name",
                );
            }
        } else if shape.is_missing() {
            return self
                .fail("variables must be declared using 'const', 'final', 'var' or a type name");
        }
        let ty = self.optional_type(&shape)?;
        Ok(Local::Variables(Variables {
            late_keyword: start.late_keyword,
            keyword: start.keyword,
            ty,
        }))
    }

    fn is_expression_after_all(&mut self, shape: &TypeShape, in_loop: bool) -> Result<bool> {
        if shape.is_missing() {
            return Ok(true);
        }
        if !shape.could_be_expression() {
            return Ok(false);
        }
        let name = shape.end;
        if let Some(question) = shape.question {
            return self.is_conditional_statement(question, name);
        }
        if self.kind_at(name) != TokenKind::KwAs {
            return Ok(false);
        }
        let after = self.kind_at(self.past(name));
        Ok(!matches!(
            after,
            TokenKind::Eq | TokenKind::Semicolon | TokenKind::Comma
        ) && !(in_loop && after == TokenKind::KwIn))
    }

    fn is_conditional_statement(&mut self, question: Place, name: Place) -> Result<bool> {
        if !self.looks_like_name(name) {
            return self.fail_at(name.token, "expected an identifier");
        }
        let after = self.past(name);
        let kind = self.kind_at(after);
        if kind == TokenKind::Eq {
            if !self.colon_may_follow(question.token) {
                return Ok(false);
            }
            let start = self.past(after).token;
            return self.remembered(after.token, |parser| {
                parser.cursor = start;
                let expression = parser.trial_expression()?;
                parser.kept.push(expression);
                Ok(Trial::Keep(parser.at(TokenKind::Colon)))
            });
        }
        Ok(!kind.is_keyword()
            && !matches!(
                kind,
                TokenKind::Semicolon | TokenKind::Comma | TokenKind::CloseParen | TokenKind::Eof
            ))
    }

    fn looks_like_local_function(&self, name: Place) -> bool {
        if !is_identifier(self.kind_at(name)) {
            return false;
        }
        let mut at = self.past(name);
        if self.kind_at(at) == TokenKind::Lt {
            match self.type_arguments_at(at) {
                Some(angles) => at = angles.end,
                None => return false,
            }
        }
        match self.kind_at(at) {
            TokenKind::OpenParen => starts_function_body(self.kind_of(self.after_group(at.token))),
            kind => kind == TokenKind::Arrow,
        }
    }

    fn local_function(&mut self, start: &LocalStart, shape: &TypeShape) -> Result<NodeId> {
        let return_type = self.optional_type(shape)?;
        let name = self.scoped_name()?;
        let type_parameters = self.type_parameters(false)?;
        let parameters = Some(self.formal_parameters(ParameterOwner::Other)?);
        let body = self.function_body(BodyUse::Concrete)?;
        let function_expression = self.add(FunctionExpression {
            type_parameters,
            parameters,
            body,
        });
        Ok(self.add(FunctionDeclaration {
            metadata: start.metadata,
            augment_keyword: None,
            external_keyword: None,
            return_type,
            property_keyword: None,
            name,
            function_expression,
        }))
    }

    fn for_statement(&mut self, await_keyword: Option<TokenId>) -> Result<NodeId> {
        let for_keyword = self.bump();
        let left_parenthesis = self.expect(TokenKind::OpenParen)?;
        let for_loop_parts = self.for_loop_parts(await_keyword.is_some())?;
        let right_parenthesis = self.expect(TokenKind::CloseParen)?;
        let body = self.loop_body()?;
        Ok(self.add(ForStatement {
            await_keyword,
            for_keyword,
            left_parenthesis,
            for_loop_parts,
            right_parenthesis,
            body,
        }))
    }

    pub(super) fn for_loop_parts(&mut self, awaited: bool) -> Result<NodeId> {
        let metadata = self.metadata()?;
        match self.local(metadata, true)? {
            Local::Function(_) => self.unexpected(),
            Local::Pattern(keyword) => self.pattern_loop(metadata, keyword, awaited),
            Local::Variables(start) => self.declared_loop(metadata, &start, awaited),
            Local::Expression => self.expression_loop(awaited),
        }
    }

    fn pattern_loop(
        &mut self,
        metadata: NodeList,
        keyword: TokenId,
        awaited: bool,
    ) -> Result<NodeId> {
        let end = self.outer_pattern_end(self.here());
        if end.is_some_and(|end| self.kind_after(end) == TokenKind::Eq) {
            let variables = self.pattern_declaration(metadata, keyword)?;
            let rest = self.loop_rest(awaited)?;
            return Ok(self.add(ForPartsWithPattern {
                variables,
                left_separator: rest.left_separator,
                condition: rest.condition,
                right_separator: rest.right_separator,
                updaters: rest.updaters,
            }));
        }
        let pattern = self.pattern(PatternUse::Declaration)?;
        let (in_keyword, iterable) = self.iterable()?;
        Ok(self.add(ForEachPartsWithPattern {
            metadata,
            keyword,
            pattern,
            in_keyword,
            iterable,
        }))
    }

    fn declared_loop(
        &mut self,
        metadata: NodeList,
        start: &Variables,
        awaited: bool,
    ) -> Result<NodeId> {
        if self.next_kind() == TokenKind::KwIn {
            let name = self.scoped_name()?;
            let loop_variable = self.add(DeclaredIdentifier {
                metadata,
                keyword: start.keyword,
                ty: start.ty,
                name,
            });
            let (in_keyword, iterable) = self.iterable()?;
            return Ok(self.add(ForEachPartsWithDeclaration {
                loop_variable,
                in_keyword,
                iterable,
            }));
        }
        let variables = self.local_variables(metadata, start)?;
        let rest = self.loop_rest(awaited)?;
        Ok(self.add(ForPartsWithDeclarations {
            variables,
            left_separator: rest.left_separator,
            condition: rest.condition,
            right_separator: rest.right_separator,
            updaters: rest.updaters,
        }))
    }

    fn expression_loop(&mut self, awaited: bool) -> Result<NodeId> {
        if self.is_identifier() && self.next_kind() == TokenKind::KwIn {
            let identifier = self.expression_name()?;
            let (in_keyword, iterable) = self.iterable()?;
            return Ok(self.add(ForEachPartsWithIdentifier {
                identifier,
                in_keyword,
                iterable,
            }));
        }
        let initialization = if self.at(TokenKind::Semicolon) {
            None
        } else {
            Some(self.expression()?)
        };
        let rest = self.loop_rest(awaited)?;
        Ok(self.add(ForPartsWithExpression {
            initialization,
            left_separator: rest.left_separator,
            condition: rest.condition,
            right_separator: rest.right_separator,
            updaters: rest.updaters,
        }))
    }

    fn iterable(&mut self) -> Result<(TokenId, NodeId)> {
        let in_keyword = self.expect(TokenKind::KwIn)?;
        let iterable = self.value()?;
        Ok((in_keyword, iterable))
    }

    fn loop_rest(&mut self, awaited: bool) -> Result<LoopRest> {
        let left_separator = self.semicolon()?;
        if awaited {
            return self.fail_at(
                left_separator,
                "the keyword 'await' isn't allowed for a normal 'for' statement",
            );
        }
        let condition = if self.at(TokenKind::Semicolon) {
            None
        } else {
            Some(self.value()?)
        };
        let right_separator = self.semicolon()?;
        let mark = self.mark();
        while !self.at(TokenKind::CloseParen) {
            let updater = self.value()?;
            self.stack.push(updater);
            if self.eat(TokenKind::Comma).is_none() {
                break;
            }
        }
        let updaters = self.finish_list(mark);
        Ok(LoopRest {
            left_separator,
            condition,
            right_separator,
            updaters,
        })
    }
}
