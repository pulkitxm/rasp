use super::Parser;
use super::annotations::Mode;
use super::sets::{
    ELEMENT_RECOVERY, EXPRESSION_FIRST, EXPRESSION_FOLLOW, NEWLINE_OPERATIONS, POSTFIX_OPERATIONS,
    PREFIX_OPERATIONS, RECEIVER_TERMINATORS, TYPE_ARGUMENTS_STOP,
};
use crate::builder::Marker;
use crate::kind::{
    ANDAND, ANNOTATED_EXPRESSION, ARRAY_ACCESS_EXPRESSION, AS_KEYWORD, AS_SAFE, AT,
    BINARY_EXPRESSION, BINARY_WITH_TYPE, BOOLEAN_CONSTANT, CALL_EXPRESSION,
    CALLABLE_REFERENCE_EXPRESSION, CHARACTER_CONSTANT, CHARACTER_LITERAL, CLASS_KEYWORD,
    CLASS_LITERAL_EXPRESSION, CLOSING_QUOTE, COLLECTION_LITERAL_EXPRESSION, COLON, COLONCOLON,
    COMMA, CONTEXT_KEYWORD, DANGLING_NEWLINE, DIV, DIVEQ, DOT, DOT_QUALIFIED_EXPRESSION, ELVIS, EQ,
    EQEQ, EQEQEQ, ERROR_SAFE_ACCESS_EXPRESSION, ESCAPE_SEQUENCE, ESCAPE_STRING_TEMPLATE_ENTRY,
    EXCLEQ, EXCLEQEQEQ, FALSE_KEYWORD, FLOAT_CONSTANT, FLOAT_LITERAL, FUN_KEYWORD, GT, GTEQ,
    IDENTIFIER, IN_KEYWORD, INDICES, INTEGER_CONSTANT, INTEGER_LITERAL, INTERFACE_KEYWORD,
    INTERPOLATION_PREFIX, IS_EXPRESSION, IS_KEYWORD, Kind, LABEL, LABEL_QUALIFIER,
    LABELED_EXPRESSION, LAMBDA_ARGUMENT, LBRACE, LBRACKET, LITERAL_STRING_TEMPLATE_ENTRY,
    LONG_STRING_TEMPLATE_ENTRY, LONG_TEMPLATE_ENTRY_END, LONG_TEMPLATE_ENTRY_START, LPAR, LT, LTEQ,
    MINUS, MINUSEQ, MUL, MULTEQ, NOT_IN, NOT_IS, NULL, NULL_KEYWORD, OPEN_QUOTE,
    OPERATION_REFERENCE, OROR, PARENTHESIZED, PERC, PERCEQ, PLUS, PLUSEQ, POSTFIX_EXPRESSION,
    PREFIX_EXPRESSION, QUEST, RANGE, RANGE_UNTIL, RBRACKET, REFERENCE_EXPRESSION,
    REGULAR_STRING_PART, RPAR, SAFE_ACCESS, SAFE_ACCESS_EXPRESSION, SHORT_STRING_TEMPLATE_ENTRY,
    SHORT_TEMPLATE_ENTRY_START, STRING_INTERPOLATION_PREFIX, STRING_TEMPLATE, SUPER_EXPRESSION,
    SUPER_KEYWORD, THIS_EXPRESSION, THIS_KEYWORD, TRUE_KEYWORD, TYPE_ARGUMENT_LIST,
    TYPEALIAS_KEYWORD, VAL_KEYWORD, VALUE_ARGUMENT, VALUE_ARGUMENT_LIST, VALUE_ARGUMENT_NAME,
    VAR_KEYWORD,
};
use crate::lexer::SOFT_KEYWORDS;

const AS_LEVEL: i32 = 0;
const INFIX_LEVEL: i32 = 4;
const IN_LEVEL: i32 = 6;
const LAST_LEVEL: i32 = 11;

fn binary_level(kind: Kind) -> Option<i32> {
    Some(match kind {
        AS_KEYWORD | AS_SAFE => AS_LEVEL,
        MUL | DIV | PERC => 1,
        PLUS | MINUS => 2,
        RANGE | RANGE_UNTIL => 3,
        IDENTIFIER => INFIX_LEVEL,
        ELVIS => 5,
        IN_KEYWORD | NOT_IN | IS_KEYWORD | NOT_IS => IN_LEVEL,
        LT | GT | LTEQ | GTEQ => 7,
        EQEQ | EXCLEQ | EQEQEQ | EXCLEQEQEQ => 8,
        ANDAND => 9,
        OROR => 10,
        EQ | PLUSEQ | MINUSEQ | MULTEQ | DIVEQ | PERCEQ => LAST_LEVEL,
        _ if SOFT_KEYWORDS.contains(kind) => INFIX_LEVEL,
        _ => return None,
    })
}

impl Parser<'_> {
    pub(super) fn parse_expression(&mut self) {
        self.parse_expression_or("Expecting an expression");
    }

    fn parse_expression_or(&mut self, message: &'static str) {
        if self.at_set(&EXPRESSION_FIRST) {
            self.parse_binary(LAST_LEVEL);
        } else {
            self.error(message);
        }
    }

    fn interrupted(&mut self) -> bool {
        let kind = self.kind();
        !NEWLINE_OPERATIONS.contains(kind) && self.builder.newline_before()
    }

    fn parse_binary(&mut self, highest: i32) -> i32 {
        let mut lowest = 0;
        if self.descend() {
            lowest = self.parse_binary_operations(highest);
        }
        self.ascend();
        lowest
    }

    fn parse_binary_operations(&mut self, highest: i32) -> i32 {
        let mut expression = self.mark();
        self.parse_prefix();
        let mut lowest = 0;
        while !self.interrupted() {
            let operation = self.kind();
            let Some(level) = binary_level(operation) else {
                break;
            };
            if level > highest || level < lowest {
                break;
            }
            if level == INFIX_LEVEL && operation != IDENTIFIER {
                self.builder.remap(IDENTIFIER);
            }
            self.parse_operation();
            let kind = match operation {
                AS_KEYWORD | AS_SAFE => {
                    self.parse_single_type();
                    lowest = AS_LEVEL;
                    BINARY_WITH_TYPE
                }
                IS_KEYWORD | NOT_IS => {
                    self.parse_single_type();
                    lowest = IN_LEVEL;
                    IS_EXPRESSION
                }
                _ => {
                    lowest = self.parse_binary(level - 1);
                    BINARY_EXPRESSION
                }
            };
            self.done(expression, kind);
            expression = self.builder.precede(expression);
        }
        self.discard(expression);
        lowest
    }

    fn parse_operation(&mut self) {
        let operation = self.mark();
        self.advance();
        self.done(operation, OPERATION_REFERENCE);
    }

    fn parse_prefix(&mut self) {
        if self.descend() {
            self.parse_prefix_contents();
        }
        self.ascend();
    }

    fn parse_prefix_contents(&mut self) {
        if self.at(AT) {
            if !self.parse_local_declaration(false, false) {
                let expression = self.mark();
                self.parse_annotations(Mode::Default);
                self.parse_prefix();
                self.done(expression, ANNOTATED_EXPRESSION);
            }
            return;
        }
        self.builder.push_joining(false);
        let label = self.at_label_definition();
        let operation = !label && self.at_set(&PREFIX_OPERATIONS);
        if operation {
            let expression = self.mark();
            self.parse_operation();
            self.builder.pop_joining();
            self.parse_prefix();
            self.done(expression, PREFIX_EXPRESSION);
            return;
        }
        self.builder.pop_joining();
        if label {
            let expression = self.mark();
            self.parse_label_definition();
            self.parse_prefix();
            self.done(expression, LABELED_EXPRESSION);
        } else {
            self.parse_postfix();
        }
    }

    pub(super) fn at_label_definition(&mut self) -> bool {
        (self.at(IDENTIFIER) && self.builder.raw_forward(1) == AT) || self.at(AT)
    }

    pub(super) fn parse_label_definition(&mut self) {
        if self.at(AT) {
            self.error_and_advance("Expecting identifier before '@' in label definition", 1);
        } else {
            self.parse_label();
        }
    }

    fn parse_label(&mut self) {
        let qualifier = self.mark();
        let label = self.mark();
        self.advance_by(2);
        self.done(label, LABEL);
        self.done(qualifier, LABEL_QUALIFIER);
    }

    pub(super) fn parse_label_reference(&mut self) {
        if !self.at(AT) || self.builder.newline_before() {
            return;
        }
        if self.after_trivia() {
            self.error("There should be no space or comments before '@' in label reference");
        }
        if self.builder.raw_forward(1) == IDENTIFIER {
            self.parse_label();
        } else {
            self.error_and_advance("Label must be named", 1);
        }
    }

    fn parse_double_colon(&mut self, expression: Marker) -> bool {
        if !self.consume(COLONCOLON) {
            return false;
        }
        if self.consume(CLASS_KEYWORD) {
            self.done(expression, CLASS_LITERAL_EXPRESSION);
            return true;
        }
        self.parse_simple_name();
        if self.at(LT) {
            let arguments = self.mark();
            if self.parse_type_argument_list(&TYPE_ARGUMENTS_STOP) {
                self.builder
                    .error_marker(arguments, "Type arguments are not allowed");
            } else {
                self.rollback(arguments);
            }
        }
        if self.at(LPAR) && !self.builder.newline_before() {
            let call = self.mark();
            self.parse_call_suffix();
            self.builder.error_marker(
                call,
                "This syntax is reserved for future use; to call a reference, enclose it in parentheses: (foo::bar)(args)",
            );
        }
        self.done(expression, CALLABLE_REFERENCE_EXPRESSION);
        true
    }

    fn skip_question_marks(&mut self) {
        if !self.at(QUEST) {
            return;
        }
        let mut count = 1;
        while self.look_ahead(count) == QUEST {
            count += 1;
        }
        if self.look_ahead(count) == COLONCOLON {
            self.advance_by(count);
        }
    }

    fn parse_postfix(&mut self) {
        let mut expression = self.mark();
        let mut parsed = if self.at(COLONCOLON) {
            let reference = self.mark();
            self.parse_double_colon(reference)
        } else {
            self.parse_atomic()
        };
        while !self.interrupted() {
            if self.at(LBRACKET) {
                self.parse_collection(INDICES, "Expecting an index element");
                self.done(expression, ARRAY_ACCESS_EXPRESSION);
            } else if self.parse_call_suffix() {
                self.done(expression, CALL_EXPRESSION);
            } else if self.at_set(&RECEIVER_TERMINATORS) {
                let kind = match self.kind() {
                    DOT => DOT_QUALIFIED_EXPRESSION,
                    SAFE_ACCESS => SAFE_ACCESS_EXPRESSION,
                    _ => ERROR_SAFE_ACCESS_EXPRESSION,
                };
                self.advance();
                if !parsed {
                    self.discard(expression);
                    expression = self.mark();
                    parsed = self.parse_atomic();
                    continue;
                }
                self.parse_selector();
                self.done(expression, kind);
            } else if self.at_set(&POSTFIX_OPERATIONS) {
                self.parse_operation();
                self.done(expression, POSTFIX_EXPRESSION);
            } else {
                self.skip_question_marks();
                if !self.parse_double_colon(expression) {
                    break;
                }
            }
            expression = self.builder.precede(expression);
        }
        self.discard(expression);
    }

    fn parse_selector(&mut self) {
        let call = self.mark();
        self.parse_atomic();
        let complete = !self.builder.newline_before() && self.parse_call_suffix();
        self.done_if(call, CALL_EXPRESSION, complete);
    }

    fn parse_call_suffix(&mut self) -> bool {
        if self.parse_trailing_lambdas() {
            return true;
        }
        if self.at(LPAR) {
            self.parse_value_arguments();
            self.parse_trailing_lambdas();
            return true;
        }
        if !self.at(LT) {
            return false;
        }
        let arguments = self.mark();
        if !self.parse_type_argument_list(&TYPE_ARGUMENTS_STOP) {
            self.rollback(arguments);
            return false;
        }
        self.done(arguments, TYPE_ARGUMENT_LIST);
        if !self.builder.newline_before() && self.at(LPAR) {
            self.parse_value_arguments();
        }
        self.parse_trailing_lambdas();
        true
    }

    fn parse_trailing_lambdas(&mut self) -> bool {
        if self
            .by_clause
            .is_some_and(|depth| self.builder.newlines_depth() <= depth)
        {
            return false;
        }
        let mut found = false;
        loop {
            if !(matches!(self.kind(), LBRACE | AT)
                || self.at(IDENTIFIER) && self.builder.raw_forward(1) == AT)
            {
                return found;
            }
            let argument = self.mark();
            if !self.parse_annotated_lambda(false) {
                self.discard(argument);
                return found;
            }
            self.done(argument, LAMBDA_ARGUMENT);
            found = true;
        }
    }

    pub(super) fn parse_annotated_lambda(&mut self, prefer_block: bool) -> bool {
        let annotated = self.mark();
        let annotations = self.parse_annotations(Mode::Default);
        let labeled = self.mark();
        let label = self.at_label_definition();
        if label {
            self.parse_label_definition();
        }
        if !self.at(LBRACE) {
            self.rollback(annotated);
            return false;
        }
        self.parse_function_literal(prefer_block, true);
        self.done_if(labeled, LABELED_EXPRESSION, label);
        self.done_if(annotated, ANNOTATED_EXPRESSION, annotations);
        true
    }

    fn parse_atomic(&mut self) -> bool {
        match self.kind() {
            LPAR => self.parse_parenthesized(),
            LBRACKET => {
                self.parse_collection(COLLECTION_LITERAL_EXPRESSION, "Expecting an element");
            }
            THIS_KEYWORD => self.parse_this(),
            SUPER_KEYWORD => self.parse_super(),
            LBRACE => self.parse_function_literal(false, true),
            INTERPOLATION_PREFIX | OPEN_QUOTE => self.parse_string(),
            TRUE_KEYWORD | FALSE_KEYWORD => self.parse_token(BOOLEAN_CONSTANT),
            INTEGER_LITERAL => self.parse_token(INTEGER_CONSTANT),
            CHARACTER_LITERAL => self.parse_token(CHARACTER_CONSTANT),
            FLOAT_LITERAL => self.parse_token(FLOAT_CONSTANT),
            NULL_KEYWORD => self.parse_token(NULL),
            IDENTIFIER => {
                let context = self.at(CONTEXT_KEYWORD) && self.look_ahead(1) == LPAR;
                if !context || !self.parse_local_declaration(true, false) {
                    self.parse_simple_name();
                }
            }
            CLASS_KEYWORD | INTERFACE_KEYWORD | FUN_KEYWORD | VAL_KEYWORD | VAR_KEYWORD
            | TYPEALIAS_KEYWORD => {
                let newline = self.builder.newline_before();
                if !self.parse_local_declaration(newline, false) {
                    self.missing_element();
                    return false;
                }
            }
            kind => {
                if !self.parse_control(kind) {
                    self.missing_element();
                    return false;
                }
            }
        }
        true
    }

    fn missing_element(&mut self) {
        self.error_with_recovery("Expecting an element", &ELEMENT_RECOVERY);
    }

    fn parse_token(&mut self, kind: Kind) {
        let marker = self.mark();
        self.advance();
        self.done(marker, kind);
    }

    pub(super) fn parse_simple_name(&mut self) {
        let name = self.mark();
        self.expect(IDENTIFIER, "Expecting an identifier");
        self.done(name, REFERENCE_EXPRESSION);
    }

    fn parse_this(&mut self) {
        let expression = self.mark();
        self.parse_token(REFERENCE_EXPRESSION);
        self.parse_label_reference();
        self.done(expression, THIS_EXPRESSION);
    }

    fn parse_super(&mut self) {
        let expression = self.mark();
        self.parse_token(REFERENCE_EXPRESSION);
        if self.at(LT) {
            let supertype = self.mark();
            self.disable_newlines();
            self.advance();
            self.parse_type();
            if self.consume(GT) {
                self.discard(supertype);
            } else {
                self.rollback(supertype);
            }
            self.restore_newlines();
        }
        self.parse_label_reference();
        self.done(expression, SUPER_EXPRESSION);
    }

    fn parse_parenthesized(&mut self) {
        let expression = self.mark();
        self.disable_newlines();
        self.advance();
        if self.at(RPAR) {
            self.error("Expecting an expression");
        } else {
            self.parse_expression();
        }
        self.expect(RPAR, "Expecting ')'");
        self.restore_newlines();
        self.done(expression, PARENTHESIZED);
    }

    fn parse_collection(&mut self, kind: Kind, message: &'static str) {
        let collection = self.mark();
        self.disable_newlines();
        self.advance();
        if kind == INDICES && self.at(RBRACKET) {
            self.error(message);
        }
        while !self.at(RBRACKET) {
            self.parse_expression_or(message);
            if !self.consume(COMMA) {
                break;
            }
        }
        self.expect(RBRACKET, "Expecting ']'");
        self.restore_newlines();
        self.done(collection, kind);
    }

    fn parse_string(&mut self) {
        let template = self.mark();
        if self.at(INTERPOLATION_PREFIX) {
            self.parse_token(STRING_INTERPOLATION_PREFIX);
        }
        self.advance();
        while !self.eof() && !matches!(self.kind(), CLOSING_QUOTE | DANGLING_NEWLINE) {
            self.parse_string_element();
        }
        if self.at(DANGLING_NEWLINE) {
            self.error_and_advance("Expecting '\"'", 1);
        } else {
            self.expect(CLOSING_QUOTE, "Expecting '\"'");
        }
        self.done(template, STRING_TEMPLATE);
    }

    fn parse_string_element(&mut self) {
        match self.kind() {
            REGULAR_STRING_PART => self.parse_token(LITERAL_STRING_TEMPLATE_ENTRY),
            ESCAPE_SEQUENCE => self.parse_token(ESCAPE_STRING_TEMPLATE_ENTRY),
            SHORT_TEMPLATE_ENTRY_START => self.parse_short_template(),
            LONG_TEMPLATE_ENTRY_START => self.parse_long_template(),
            _ => self.error_and_advance("Unexpected token in a string template", 1),
        }
    }

    fn parse_short_template(&mut self) {
        let entry = self.mark();
        self.advance();
        if self.at(THIS_KEYWORD) {
            let expression = self.mark();
            self.parse_token(REFERENCE_EXPRESSION);
            self.done(expression, THIS_EXPRESSION);
        } else if let Some(keyword) = self.hard_keyword() {
            self.builder.remap(keyword);
            self.error_and_advance("Keyword cannot be used as a reference", 1);
        } else {
            let reference = self.mark();
            self.expect(IDENTIFIER, "Expecting a name");
            self.done(reference, REFERENCE_EXPRESSION);
        }
        self.done(entry, SHORT_STRING_TEMPLATE_ENTRY);
    }

    fn parse_long_template(&mut self) {
        let entry = self.mark();
        self.advance();
        while !self.eof() {
            let before = self.builder.offset();
            self.parse_expression();
            if self.kind() == LONG_TEMPLATE_ENTRY_END {
                self.advance();
                break;
            }
            self.error("Expecting '}'");
            if before == self.builder.offset() {
                self.advance();
            }
        }
        self.done(entry, LONG_STRING_TEMPLATE_ENTRY);
    }

    pub(super) fn parse_value_arguments(&mut self) {
        let list = self.mark();
        self.disable_newlines();
        if self.expect_or_recover(LPAR, "Expecting an argument list", &EXPRESSION_FOLLOW) {
            while !self.at(RPAR) && !self.builder.has_failed() {
                self.parse_value_argument();
                if self.at(COLON) && self.look_ahead(1) == IDENTIFIER {
                    self.error_and_advance("Unexpected type specification", 2);
                }
                while !self.at(COMMA) && self.at_set(&EXPRESSION_FIRST) {
                    self.error("Expecting ','");
                    self.parse_value_argument();
                    if self.at(COLON) && self.look_ahead(1) == IDENTIFIER {
                        self.error_and_advance("Unexpected type specification", 2);
                    }
                }
                if !self.consume(COMMA) {
                    break;
                }
            }
            self.expect_or_recover(RPAR, "Expecting ')'", &EXPRESSION_FOLLOW);
        }
        self.restore_newlines();
        self.done(list, VALUE_ARGUMENT_LIST);
    }

    fn parse_value_argument(&mut self) {
        let argument = self.mark();
        if self.at(IDENTIFIER) && self.look_ahead(1) == EQ {
            let name = self.mark();
            self.parse_token(REFERENCE_EXPRESSION);
            self.done(name, VALUE_ARGUMENT_NAME);
            self.advance();
        }
        self.consume(MUL);
        self.parse_expression_or("Expecting an argument");
        self.done(argument, VALUE_ARGUMENT);
    }
}
