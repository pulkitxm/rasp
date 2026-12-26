use super::Parser;
use super::sets::{
    EMPTY, LAMBDA_PARAMETER_FIRST, PARAMETER_FIRST, PARAMETER_MODIFIER_STOP,
    PARAMETER_NAME_RECOVERY, TYPE_FIRST, TYPE_RECOVERY, USER_TYPE_RECOVERY,
};
use crate::builder::Marker;
use crate::kind::{
    AND, ARROW, COLON, COMMA, CONTEXT_KEYWORD, DOT, DYNAMIC_KEYWORD, DYNAMIC_TYPE, EQ, EXCL,
    FUNCTION_TYPE, FUNCTION_TYPE_RECEIVER, GT, IDENTIFIER, INTERSECTION_TYPE, Kind, KindSet,
    LBRACE, LPAR, LT, MUL, NULLABLE_TYPE, OR, PACKAGE_KEYWORD, QUEST, RBRACE, REFERENCE_EXPRESSION,
    RPAR, TYPE_ARGUMENT_LIST, TYPE_PROJECTION, TYPE_REFERENCE, UNION_TYPE, USER_TYPE,
    VALUE_PARAMETER, VALUE_PARAMETER_LIST,
};

#[derive(Clone, Copy)]
pub struct TypeRules<'s> {
    pub recovery: &'s KindSet,
    pub intersections: bool,
    pub unions: bool,
}

const ANY_TYPE: TypeRules<'static> = TypeRules {
    recovery: &EMPTY,
    intersections: true,
    unions: true,
};

const SINGLE_TYPE: TypeRules<'static> = TypeRules {
    recovery: &EMPTY,
    intersections: false,
    unions: false,
};

impl Parser<'_> {
    pub(super) fn parse_type(&mut self) {
        self.parse_type_with(ANY_TYPE);
    }

    pub(super) fn parse_single_type(&mut self) {
        self.parse_type_with(SINGLE_TYPE);
    }

    pub(super) fn parse_type_or_recover(&mut self, recovery: &KindSet) {
        self.parse_type_with(TypeRules {
            recovery,
            ..ANY_TYPE
        });
    }

    fn parse_type_with(&mut self, rules: TypeRules<'_>) {
        let reference = self.parse_type_contents(rules);
        self.done(reference, TYPE_REFERENCE);
    }

    fn parse_type_contents(&mut self, rules: TypeRules<'_>) -> Marker {
        let reference = self.mark();
        if self.descend() {
            self.parse_type_elements(rules);
        }
        self.ascend();
        reference
    }

    fn parse_type_elements(&mut self, rules: TypeRules<'_>) {
        self.parse_type_modifiers();
        let next = self.look_ahead(1);
        let qualified = next == DOT && self.look_ahead(2) == IDENTIFIER;
        let context = next == LPAR && self.at(CONTEXT_KEYWORD);
        let start = self.mark();
        if context {
            self.parse_context_parameters(true);
        }
        let mut element = self.mark();
        let mut before_dot = true;
        let mut function = false;
        if next != LT && !qualified && self.at(DYNAMIC_KEYWORD) {
            let dynamic = self.mark();
            self.advance();
            self.done(dynamic, DYNAMIC_TYPE);
        } else if self.at(IDENTIFIER)
            || self.at(PACKAGE_KEYWORD)
            || self.recover_word(0, "Mutable", false)
        {
            self.parse_user_type();
        } else if self.at(LPAR) {
            function = self.parse_parenthesized_type(start);
        } else {
            self.error_with_recovery("Type expected", &TYPE_RECOVERY.or(*rules.recovery));
            before_dot = false;
        }
        self.builder.push_joining(false);
        element = self.parse_nullable_suffix(element);
        self.builder.pop_joining();
        let mut combined = false;
        if rules.intersections && self.at(AND) {
            element = self.parse_type_combination(element, AND, rules.recovery);
            combined = true;
        }
        if rules.unions && self.at(OR) {
            element = self.parse_type_combination(element, OR, rules.recovery);
            combined = true;
        }
        if before_dot && !combined && !function && self.at(DOT) {
            self.parse_receiver_function_type(start, element);
            function = true;
        }
        if context && !function {
            self.error_with_recovery(
                "Function type expected expected",
                &TYPE_RECOVERY.or(*rules.recovery),
            );
        }
        self.discard(element);
        self.discard(start);
    }

    fn parse_parenthesized_type(&mut self, start: Marker) -> bool {
        if !self.builder.is_list_before_arrow() {
            let marker = self.mark();
            self.advance();
            let inner = self.parse_type_contents(ANY_TYPE);
            self.discard(inner);
            if self.at(RPAR) && self.look_ahead(1) != ARROW {
                self.advance();
                self.discard(marker);
                return false;
            }
            self.rollback(marker);
        }
        let function = self.builder.precede(start);
        self.parse_function_type(function);
        true
    }

    fn parse_type_combination(&mut self, first: Marker, separator: Kind, set: &KindSet) -> Marker {
        let element = self.builder.precede(first);
        let combination = self.builder.precede(first);
        self.done(first, TYPE_REFERENCE);
        let rules = TypeRules {
            recovery: set,
            intersections: true,
            unions: false,
        };
        while self.consume(separator) {
            self.parse_type_with(rules);
            if separator == AND {
                break;
            }
        }
        let kind = if separator == AND {
            INTERSECTION_TYPE
        } else {
            UNION_TYPE
        };
        self.done(combination, kind);
        element
    }

    fn parse_receiver_function_type(&mut self, start: Marker, element: Marker) {
        let function = self.builder.precede(start);
        let reference = self.builder.precede(element);
        let receiver = self.builder.precede(reference);
        self.done(reference, TYPE_REFERENCE);
        self.done(receiver, FUNCTION_TYPE_RECEIVER);
        self.advance();
        if self.at(LPAR) {
            self.parse_function_type(function);
        } else {
            self.discard(function);
            self.error("Expecting function type");
        }
    }

    fn parse_nullable_suffix(&mut self, mut element: Marker) -> Marker {
        while self.at(QUEST) && self.builder.raw_forward(1) != COLON {
            let outer = self.builder.precede(element);
            self.advance();
            self.done(element, NULLABLE_TYPE);
            element = outer;
        }
        element
    }

    pub(super) fn parse_user_type(&mut self) {
        let mut user_type = self.mark();
        if self.at(PACKAGE_KEYWORD) {
            self.error_and_advance("Expecting an element", 1);
            self.expect_or_recover(
                DOT,
                "Expecting '.'",
                &KindSet::new(&[IDENTIFIER, LBRACE, RBRACE]),
            );
        }
        let mut reference = self.mark();
        loop {
            self.recover_word(0, "Mutable", true);
            if !self.expect_or_recover(IDENTIFIER, "Expecting type name", &USER_TYPE_RECOVERY) {
                self.discard(reference);
                break;
            }
            self.done(reference, REFERENCE_EXPRESSION);
            self.parse_type_arguments();
            if self.at(EXCL) {
                self.error_and_advance("Unexpected token", 1);
            }
            if !self.at(DOT)
                || (self.look_ahead(1) == LPAR && !self.recover_word(1, "Mutable", false))
            {
                break;
            }
            let outer = self.builder.precede(user_type);
            self.done(user_type, USER_TYPE);
            user_type = outer;
            self.advance();
            reference = self.mark();
        }
        self.done(user_type, USER_TYPE);
    }

    fn recover_word(&mut self, steps: usize, word: &str, consume: bool) -> bool {
        if self.look_ahead(steps) != LPAR
            || self.look_ahead(steps + 1) != IDENTIFIER
            || self.look_ahead(steps + 2) != RPAR
            || self.look_ahead(steps + 3) != IDENTIFIER
        {
            return false;
        }
        let marker = self.mark();
        self.advance_by(steps + 1);
        let found = self.builder.current_text() == word;
        if found && consume {
            self.advance_by(2);
            self.builder.error_marker(marker, "Unexpected tokens");
        } else {
            self.rollback(marker);
        }
        found
    }

    pub(super) fn parse_type_arguments(&mut self) {
        if self.at(LT) {
            let list = self.mark();
            self.parse_type_argument_list(&EMPTY);
            self.done(list, TYPE_ARGUMENT_LIST);
        }
    }

    pub(super) fn parse_type_argument_list(&mut self, recovery: &KindSet) -> bool {
        self.disable_newlines();
        self.advance();
        loop {
            let projection = self.mark();
            self.recover_word(0, "out", true);
            self.parse_type_argument_modifiers();
            if !self.consume(MUL) {
                self.parse_type_or_recover(recovery);
            }
            self.done(projection, TYPE_PROJECTION);
            if !self.consume(COMMA) || self.at(GT) {
                break;
            }
        }
        let closed = self.consume(GT);
        if !closed {
            self.error("Expecting a '>'");
        }
        self.restore_newlines();
        closed
    }

    fn parse_function_type(&mut self, function: Marker) {
        self.parse_value_parameters(true, true, &EMPTY);
        self.expect_or_recover(
            ARROW,
            "Expecting '->' to specify return type of a function type",
            &TYPE_FIRST,
        );
        self.parse_type();
        self.done(function, FUNCTION_TYPE);
    }

    pub(super) fn parse_value_parameters(
        &mut self,
        in_function_type: bool,
        typed: bool,
        recovery: &KindSet,
    ) {
        let list = self.mark();
        self.disable_newlines();
        self.parse_parameters(in_function_type, recovery, &mut |parser: &mut Self| {
            if !in_function_type {
                parser.parse_value_parameter(false, typed);
            } else if !parser.parse_value_parameter(true, typed) {
                let parameter = parser.mark();
                parser.parse_function_type_parameter_modifiers();
                parser.parse_type();
                parser.done_declaration(parameter, VALUE_PARAMETER, false);
            }
            true
        });
        self.restore_newlines();
        self.done(list, VALUE_PARAMETER_LIST);
    }

    pub(super) fn parse_parameters(
        &mut self,
        in_function_type: bool,
        recovery: &KindSet,
        parse_parameter: &mut dyn FnMut(&mut Self) -> bool,
    ) -> bool {
        let valid = self.descend()
            && self.parse_parameter_loop(in_function_type, recovery, parse_parameter);
        self.ascend();
        valid
    }

    fn parse_parameter_loop(
        &mut self,
        in_function_type: bool,
        recovery: &KindSet,
        parse_parameter: &mut dyn FnMut(&mut Self) -> bool,
    ) -> bool {
        self.advance();
        let mut valid = true;
        if !self.at(RPAR) && !self.at_set(recovery) {
            while !self.at(RPAR) && !self.builder.has_failed() {
                let before = self.builder.offset();
                valid &= parse_parameter(self);
                if self.consume(COMMA) || self.at(COLON) {
                    continue;
                }
                if !self.at(RPAR) {
                    self.error("Expecting comma or ')'");
                    valid = false;
                }
                let first = if in_function_type {
                    &LAMBDA_PARAMETER_FIRST
                } else {
                    &PARAMETER_FIRST
                };
                if !self.at_set(first) || before == self.builder.offset() {
                    break;
                }
            }
        }
        self.expect_or_recover(RPAR, "Expecting ')'", recovery) && valid
    }

    pub(super) fn parse_value_parameter(&mut self, optional: bool, typed: bool) -> bool {
        let parameter = self.mark();
        self.parse_modifiers(&PARAMETER_MODIFIER_STOP, false);
        if self.at_property_keyword() {
            self.advance();
        }
        if !self.parse_parameter_rest(typed) && optional {
            self.rollback(parameter);
            return false;
        }
        self.done_declaration(parameter, VALUE_PARAMETER, false);
        true
    }

    fn parse_parameter_rest(&mut self, typed: bool) -> bool {
        let mut valid = true;
        if self.at(COMMA) || self.at(RPAR) {
            self.error("Expecting a parameter declaration");
            valid = false;
        } else if self.at(IDENTIFIER) && self.look_ahead(1) == LT {
            self.error("Parameter name expected");
            valid = false;
            self.parse_type();
        } else if self.at(COLON) {
            self.error("Parameter name expected");
            self.advance();
            self.parse_type();
        } else {
            self.expect_or_recover(
                IDENTIFIER,
                "Parameter name expected",
                &PARAMETER_NAME_RECOVERY,
            );
            if self.consume(COLON) {
                if self.at(IDENTIFIER) && self.look_ahead(1) == COLON {
                    self.error("Type reference expected");
                    return false;
                }
                self.parse_type();
            } else if typed {
                self.error_with_recovery(
                    "Parameters must have type annotation",
                    &PARAMETER_NAME_RECOVERY,
                );
                valid = false;
            }
        }
        if self.consume(EQ) {
            self.parse_expression();
        }
        valid
    }
}
