use super::Parser;
use super::annotations::Mode;
use super::declarations::{Name, Place};
use super::sets::{
    EMPTY, EXPRESSION_FIRST, LAMBDA_DESTRUCTURING_FOLLOW, LAMBDA_DESTRUCTURING_RECOVERY,
    STATEMENT_FIRST, STATEMENT_QUICK_RECOVERY,
};
use crate::builder::{Binder, Marker};
use crate::kind::{
    ANNOTATED_EXPRESSION, ARROW, AT, BLOCK, COLON, COMMA, DESTRUCTURING_DECLARATION,
    EOL_OR_SEMICOLON, FUN_KEYWORD, FUNCTION_LITERAL, IDENTIFIER, KindSet, LAMBDA_EXPRESSION,
    LBRACE, LBRACKET, LPAR, OBJECT_KEYWORD, PROPERTY, RBRACE, SCRIPT_INITIALIZER, SEMICOLON,
    VALUE_PARAMETER, VALUE_PARAMETER_LIST,
};

impl Parser<'_> {
    pub(super) fn parse_statements(&mut self, script: bool) {
        const SEVERAL: &str =
            "Unexpected tokens (use ';' to separate expressions on the same line)";
        while self.consume(SEMICOLON) {}
        while !self.eof() && !self.at(RBRACE) {
            if !self.at_set(&STATEMENT_FIRST) {
                self.error_and_advance("Expecting an element", 1);
            }
            if self.at_set(&STATEMENT_FIRST) {
                self.parse_statement(script);
            }
            if self.at(SEMICOLON) {
                while self.consume(SEMICOLON) {}
            } else if self.at(RBRACE) {
                break;
            } else if !script && !self.builder.newline_before() {
                if self.at_set(&STATEMENT_QUICK_RECOVERY) {
                    self.error(SEVERAL);
                } else {
                    self.error_until(SEVERAL, &KindSet::new(&[EOL_OR_SEMICOLON, LBRACE, RBRACE]));
                }
            }
        }
    }

    fn parse_statement(&mut self, script: bool) {
        if self.parse_local_declaration(false, script) {
            return;
        }
        if !self.at_set(&EXPRESSION_FIRST) {
            self.error_and_advance("Expecting a statement", 1);
        } else if script {
            let initializer = self.mark();
            self.parse_block_level_expression();
            self.done(initializer, SCRIPT_INITIALIZER);
        } else {
            self.parse_block_level_expression();
        }
    }

    pub(super) fn parse_block_level_expression(&mut self) {
        if !self.at(AT) {
            self.parse_expression();
            return;
        }
        let expression = self.mark();
        self.parse_annotations(Mode::Default);
        if !self.builder.newline_before() {
            self.rollback(expression);
            self.parse_expression();
            return;
        }
        if self.descend() {
            self.parse_block_level_expression();
        }
        self.ascend();
        self.done(expression, ANNOTATED_EXPRESSION);
    }

    pub(super) fn parse_local_declaration(&mut self, function_only: bool, script: bool) -> bool {
        let declaration = self.mark();
        let modifiers = self.parse_modifiers(&EMPTY, true);
        let keyword = self.kind();
        let kind = if function_only {
            if keyword == FUN_KEYWORD {
                self.parse_function(true)
            } else {
                None
            }
        } else if keyword == OBJECT_KEYWORD && matches!(self.look_ahead(1), COLON | LBRACE) {
            None
        } else {
            let place = if script { Place::Script } else { Place::Local };
            self.parse_common_declaration(modifiers, Name::Required, place)
        };
        let Some(kind) = kind else {
            self.rollback(declaration);
            return false;
        };
        let plain_comments = !matches!(kind, PROPERTY | DESTRUCTURING_DECLARATION);
        self.done_declaration(declaration, kind, plain_comments);
        true
    }

    pub(super) fn parse_function_literal(&mut self, prefer_block: bool, collapse: bool) {
        let expression = self.mark();
        let literal = self.mark();
        self.enable_newlines();
        self.advance();
        let parameters = self.parse_lambda_parameters();
        if !parameters && prefer_block {
            self.discard(literal);
            self.parse_statements(false);
            self.expect(RBRACE, "Expecting '}'");
            self.done(expression, BLOCK);
        } else if collapse {
            self.skip_block();
            self.done(literal, FUNCTION_LITERAL);
            self.builder.collapse(expression, LAMBDA_EXPRESSION);
        } else {
            let body = self.mark();
            self.parse_statements(false);
            self.done(body, BLOCK);
            self.builder.bind_start(body, Binder::AllPrecedingComments);
            self.builder.bind_end(body, Binder::AllTrailingComments);
            self.expect(RBRACE, "Expecting '}'");
            self.done(literal, FUNCTION_LITERAL);
            self.done(expression, LAMBDA_EXPRESSION);
        }
        self.restore_newlines();
    }

    fn parse_lambda_parameters(&mut self) -> bool {
        match self.kind() {
            ARROW => {
                let list = self.mark();
                self.done(list, VALUE_PARAMETER_LIST);
                self.advance();
                true
            }
            IDENTIFIER | COLON | LPAR | LBRACKET => {
                let start = self.mark();
                let preferred = matches!(self.look_ahead(1), COMMA | COLON);
                self.parse_lambda_parameter_list();
                self.finish_lambda_parameters(start, preferred)
            }
            _ => false,
        }
    }

    fn finish_lambda_parameters(&mut self, start: Marker, preferred: bool) -> bool {
        if self.consume(ARROW) {
            self.discard(start);
            return true;
        }
        if preferred && self.at(RBRACE) {
            self.discard(start);
            self.error("An -> is expected");
            return true;
        }
        self.rollback(start);
        false
    }

    fn parse_lambda_parameter_list(&mut self) {
        let list = self.mark();
        while !self.eof() && !self.at(ARROW) {
            let parameter = self.mark();
            if self.at(COLON) {
                self.error("Expecting parameter name");
            } else if self.at(LPAR) || self.at(LBRACKET) {
                self.parse_parameter_destructuring(
                    &LAMBDA_DESTRUCTURING_FOLLOW,
                    &LAMBDA_DESTRUCTURING_RECOVERY,
                );
            } else {
                self.expect_or_recover(
                    IDENTIFIER,
                    "Expecting parameter name",
                    &KindSet::new(&[ARROW]),
                );
            }
            if self.consume(COLON) {
                self.parse_type_or_recover(&KindSet::new(&[ARROW, COMMA]));
            }
            self.done(parameter, VALUE_PARAMETER);
            if self.at(ARROW) {
                break;
            }
            if !self.consume(COMMA) {
                self.error("Expecting '->' or ','");
                break;
            }
        }
        self.done(list, VALUE_PARAMETER_LIST);
    }
}
