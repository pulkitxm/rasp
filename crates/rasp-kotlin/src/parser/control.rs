use super::Parser;
use super::declarations::{Name, Place};
use super::members::Destructuring;
use super::sets::{
    CATCH_RECOVERY, EXPRESSION_FIRST, LOOP_DESTRUCTURING_FOLLOW, LOOP_DESTRUCTURING_RECOVERY,
    WHEN_CONDITION_RECOVERY, WHEN_CONDITION_RECOVERY_WITH_ARROW,
};
use crate::builder::Binder;
use crate::kind::{
    ANDAND, ARROW, BODY, BREAK, BREAK_KEYWORD, CATCH, CATCH_KEYWORD, COLON, COMMA, CONDITION,
    CONTINUE, CONTINUE_KEYWORD, DESTRUCTURING_DECLARATION, DO_KEYWORD, DO_WHILE, DOT, ELSE,
    ELSE_KEYWORD, EOL_OR_SEMICOLON, EQ, FINALLY, FINALLY_KEYWORD, FOR, FOR_KEYWORD, IDENTIFIER, IF,
    IF_KEYWORD, IN_KEYWORD, IS_KEYWORD, Kind, KindSet, LBRACE, LBRACKET, LOOP_RANGE, LPAR, NOT_IN,
    NOT_IS, OBJECT_DECLARATION, OBJECT_KEYWORD, OBJECT_LITERAL, OPERATION_REFERENCE, RBRACE,
    RETURN, RETURN_KEYWORD, RPAR, SEMICOLON, THEN, THROW, THROW_KEYWORD, TRY, TRY_KEYWORD,
    VAL_KEYWORD, VALUE_PARAMETER, VALUE_PARAMETER_LIST, WHEN, WHEN_CONDITION_IN_RANGE,
    WHEN_CONDITION_IS_PATTERN, WHEN_CONDITION_WITH_EXPRESSION, WHEN_ENTRY, WHEN_ENTRY_GUARD,
    WHEN_KEYWORD, WHILE, WHILE_KEYWORD,
};

impl Parser<'_> {
    pub(super) fn parse_control(&mut self, keyword: Kind) -> bool {
        let kind = match keyword {
            OBJECT_KEYWORD => OBJECT_LITERAL,
            THROW_KEYWORD => THROW,
            RETURN_KEYWORD => RETURN,
            CONTINUE_KEYWORD => CONTINUE,
            BREAK_KEYWORD => BREAK,
            IF_KEYWORD => IF,
            WHEN_KEYWORD => WHEN,
            TRY_KEYWORD => TRY,
            FOR_KEYWORD => FOR,
            WHILE_KEYWORD => WHILE,
            DO_KEYWORD => DO_WHILE,
            _ => return false,
        };
        let marker = self.mark();
        if keyword == OBJECT_KEYWORD {
            let declaration = self.mark();
            self.parse_object(Name::Prohibited, false);
            self.done(declaration, OBJECT_DECLARATION);
        } else {
            self.advance();
        }
        match keyword {
            THROW_KEYWORD => self.parse_expression(),
            RETURN_KEYWORD => {
                self.parse_label_reference();
                if self.at_set(&EXPRESSION_FIRST) && !self.at_line_end() {
                    self.parse_expression();
                }
            }
            CONTINUE_KEYWORD | BREAK_KEYWORD => self.parse_label_reference(),
            IF_KEYWORD => self.parse_if(),
            WHEN_KEYWORD => self.parse_when(),
            TRY_KEYWORD => self.parse_try(),
            FOR_KEYWORD => self.parse_for(),
            WHILE_KEYWORD => {
                self.parse_condition();
                self.parse_loop_body();
            }
            DO_KEYWORD => {
                if !self.at(WHILE_KEYWORD) {
                    self.parse_loop_body();
                }
                if self.expect(
                    WHILE_KEYWORD,
                    "Expecting 'while' followed by a post-condition",
                ) {
                    self.parse_condition();
                }
            }
            _ => {}
        }
        self.done(marker, kind);
        true
    }

    fn parse_condition(&mut self) {
        self.disable_newlines();
        if self.expect_or_recover(
            LPAR,
            "Expecting a condition in parentheses '(...)'",
            &EXPRESSION_FIRST,
        ) {
            let condition = self.mark();
            self.parse_expression();
            self.done(condition, CONDITION);
            self.expect(RPAR, "Expecting ')");
        }
        self.restore_newlines();
    }

    fn parse_loop_body(&mut self) {
        let body = self.mark();
        if !self.at(SEMICOLON) {
            self.parse_control_body();
        }
        self.done(body, BODY);
    }

    fn parse_control_body(&mut self) {
        if !self.parse_annotated_lambda(true) {
            self.parse_block_level_expression();
        }
    }

    fn parse_if(&mut self) {
        self.parse_condition();
        let then = self.mark();
        if !self.at(ELSE_KEYWORD) && !self.at(SEMICOLON) {
            self.parse_control_body();
        }
        if self.at(SEMICOLON) && self.look_ahead(1) == ELSE_KEYWORD {
            self.advance();
        }
        self.done(then, THEN);
        if self.at(ELSE_KEYWORD) && self.look_ahead(1) != ARROW {
            self.advance();
            let otherwise = self.mark();
            if !self.at(SEMICOLON) {
                self.parse_control_body();
            }
            self.done(otherwise, ELSE);
        }
    }

    fn parse_for(&mut self) {
        if self.expect_or_recover(
            LPAR,
            "Expecting '(' to open a loop range",
            &EXPRESSION_FIRST,
        ) {
            self.disable_newlines();
            if self.at(RPAR) {
                self.error("Expecting a variable name");
            } else {
                self.parse_loop_range();
            }
            if !self.consume(RPAR) {
                self.error("Expecting ')'");
            }
            self.restore_newlines();
        }
        self.parse_loop_body();
    }

    fn parse_loop_range(&mut self) {
        let parameter = self.mark();
        if !self.at(IN_KEYWORD) {
            self.parse_modifiers(&KindSet::new(&[IN_KEYWORD, RPAR, COLON]), false);
        }
        if self.at_property_keyword() {
            self.advance();
        }
        if self.at(LPAR) || self.at(LBRACKET) {
            self.parse_parameter_destructuring(
                &LOOP_DESTRUCTURING_FOLLOW,
                &LOOP_DESTRUCTURING_RECOVERY,
            );
        } else {
            self.expect_or_recover(
                IDENTIFIER,
                "Expecting a variable name",
                &KindSet::new(&[COLON, IN_KEYWORD]),
            );
            if self.consume(COLON) {
                self.parse_type_or_recover(&KindSet::new(&[IN_KEYWORD]));
            }
        }
        self.done(parameter, VALUE_PARAMETER);
        if self.expect_or_recover(
            IN_KEYWORD,
            "Expecting 'in'",
            &KindSet::new(&[LPAR, LBRACE, RPAR]),
        ) {
            let range = self.mark();
            self.parse_expression();
            self.done(range, LOOP_RANGE);
        }
    }

    pub(super) fn parse_parameter_destructuring(&mut self, follow: &KindSet, recovery: &KindSet) {
        let declaration = self.mark();
        let mode = if self.look_ahead(1) == VAL_KEYWORD {
            Destructuring::ValuesOnly
        } else {
            Destructuring::Short
        };
        self.parse_destructuring(follow, recovery, mode);
        self.done(declaration, DESTRUCTURING_DECLARATION);
    }

    fn parse_try(&mut self) {
        self.parse_block(true);
        let mut complete = false;
        while self.at(CATCH_KEYWORD) {
            complete = true;
            self.parse_catch();
        }
        if self.at(FINALLY_KEYWORD) {
            complete = true;
            let section = self.mark();
            self.advance();
            self.parse_block(true);
            self.done(section, FINALLY);
        }
        if !complete {
            self.error("Expecting 'catch' or 'finally'");
        }
    }

    fn parse_catch(&mut self) {
        const MISSING: &str = "Expecting exception variable declaration";
        let section = self.mark();
        self.advance();
        if self.at_set(&CATCH_RECOVERY) {
            self.error(MISSING);
        } else {
            let list = self.mark();
            self.expect_or_recover(LPAR, "Expecting '('", &CATCH_RECOVERY);
            if self.at_set(&CATCH_RECOVERY) {
                self.error(MISSING);
            } else {
                self.parse_value_parameter(false, true);
                self.consume(COMMA);
                self.expect_or_recover(RPAR, "Expecting ')'", &CATCH_RECOVERY);
            }
            self.done(list, VALUE_PARAMETER_LIST);
        }
        if self.at(LBRACE) {
            self.parse_block(true);
        } else {
            self.error("Expecting a block: { ... }");
        }
        self.done(section, CATCH);
    }

    fn parse_when(&mut self) {
        self.disable_newlines();
        if self.consume(LPAR) {
            self.parse_when_subject();
            self.expect(RPAR, "Expecting ')'");
        }
        self.restore_newlines();
        self.enable_newlines();
        if self.expect(LBRACE, "Expecting '{'") {
            while !self.eof() && !self.at(RBRACE) {
                self.parse_when_entry();
            }
            self.expect(RBRACE, "Expecting '}'");
        }
        self.restore_newlines();
    }

    fn parse_when_subject(&mut self) {
        let subject = self.mark();
        self.parse_annotation_modifiers(&KindSet::new(&[EQ, RPAR]));
        if self.at_property_keyword() {
            let kind = self.parse_property(Place::Local);
            self.done(subject, kind);
            self.builder
                .bind_start(subject, Binder::PrecedingDocComments);
            self.builder.bind_end(subject, Binder::TrailingComments);
        } else {
            self.rollback(subject);
            self.parse_expression();
        }
    }

    fn parse_when_entry(&mut self) {
        let entry = self.mark();
        if self.consume(ELSE_KEYWORD) {
            self.parse_when_guard();
            if !self.at(ARROW) {
                self.error_until(
                    "Expecting '->'",
                    &KindSet::new(&[ARROW, LBRACE, RBRACE, EOL_OR_SEMICOLON]),
                );
            }
            if self.consume(ARROW) {
                self.parse_when_body();
            } else if self.at(LBRACE) {
                self.parse_control_body();
            } else if !self.at_set(&WHEN_CONDITION_RECOVERY) {
                self.error_and_advance("Expecting '->'", 1);
            }
        } else {
            self.parse_when_conditions();
        }
        self.done(entry, WHEN_ENTRY);
        self.consume(SEMICOLON);
    }

    fn parse_when_body(&mut self) {
        if self.at_set(&WHEN_CONDITION_RECOVERY) {
            self.error("Expecting an element");
        } else {
            self.parse_control_body();
        }
    }

    fn parse_when_conditions(&mut self) {
        loop {
            while self.at(COMMA) {
                self.error_and_advance("Expecting a when-condition", 1);
            }
            self.parse_when_condition();
            if !self.consume(COMMA) || self.at(ARROW) {
                break;
            }
        }
        self.parse_when_guard();
        self.expect_or_recover(ARROW, "Expecting '->'", &WHEN_CONDITION_RECOVERY);
        self.parse_when_body();
    }

    fn parse_when_condition(&mut self) {
        let condition = self.mark();
        self.disable_newlines();
        let kind = match self.kind() {
            IN_KEYWORD | NOT_IN => {
                let operation = self.mark();
                self.advance();
                self.done(operation, OPERATION_REFERENCE);
                if self.at_set(&WHEN_CONDITION_RECOVERY_WITH_ARROW) {
                    self.error("Expecting an element");
                } else {
                    self.parse_expression();
                }
                WHEN_CONDITION_IN_RANGE
            }
            IS_KEYWORD | NOT_IS => {
                self.advance();
                if self.at_set(&WHEN_CONDITION_RECOVERY_WITH_ARROW) {
                    self.error("Expecting a type");
                } else {
                    self.parse_type();
                }
                WHEN_CONDITION_IS_PATTERN
            }
            RBRACE | ELSE_KEYWORD | ARROW | DOT => {
                self.error("Expecting an expression, is-condition or in-condition");
                WHEN_CONDITION_WITH_EXPRESSION
            }
            _ => {
                self.parse_expression();
                WHEN_CONDITION_WITH_EXPRESSION
            }
        };
        self.done(condition, kind);
        self.restore_newlines();
    }

    fn parse_when_guard(&mut self) {
        if self.at(ANDAND) {
            self.error_until(
                "Unexpected '&&', use 'if' to introduce additional conditions; see https://kotl.in/guards-in-when",
                &KindSet::new(&[LBRACE, RBRACE, ARROW]),
            );
        } else if self.at(IF_KEYWORD) {
            let guard = self.mark();
            self.advance();
            self.parse_expression();
            self.done(guard, WHEN_ENTRY_GUARD);
        }
    }
}
