use super::Parser;
use super::annotations::{Mode, Modifiers};
use super::sets::{
    EMPTY, FUNCTION_NAME_FOLLOW, FUNCTION_NAME_RECOVERY, OUT_OF_RECEIVER, PARAMETERS_FOLLOW,
    RECEIVER_TERMINATORS, TOP_LEVEL_DECLARATION_FIRST, TYPE_FIRST, TYPE_PARAMETER_RECOVERY,
};
use crate::builder::{Binder, Marker};
use crate::kind::{
    AS_KEYWORD, BLOCK, BLOCK_COMMENT, CLASS_KEYWORD, COLON, COMMA, CONTRACT_EFFECT,
    CONTRACT_EFFECT_LIST, CONTRACT_KEYWORD, DOT, DOT_QUALIFIED_EXPRESSION, EOL_OR_SEMICOLON, EQ,
    ERROR_SAFE_ACCESS, FILE, FUN, FUN_KEYWORD, GT, IDENTIFIER, IMPORT_ALIAS, IMPORT_DIRECTIVE,
    IMPORT_KEYWORD, IMPORT_LIST, INTERFACE_KEYWORD, KDOC, Kind, KindSet, LBRACE, LBRACKET, LPAR,
    LT, MUL, OBJECT_KEYWORD, OR, PACKAGE_DIRECTIVE, PACKAGE_KEYWORD, QUEST, RBRACE, RBRACKET,
    REFERENCE_EXPRESSION, RPAR, SAFE_ACCESS, SCRIPT, SEMICOLON, TYPE_CONSTRAINT,
    TYPE_CONSTRAINT_LIST, TYPE_PARAMETER, TYPE_PARAMETER_LIST, TYPEALIAS, TYPEALIAS_KEYWORD,
    VAL_KEYWORD, VAR_KEYWORD, WHERE_KEYWORD,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Member,
    Local,
    Script,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Name {
    Required,
    Allowed,
    Prohibited,
}

#[derive(Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "every flag is one part of the class grammar"
)]
pub struct ClassRules {
    pub object: bool,
    pub name: Name,
    pub optional_body: bool,
    pub enumeration: bool,
    pub keyword: bool,
}

const PACKAGE_NAME_MESSAGE: &str = "Package name must be a '.'-separated identifier list";

impl Parser<'_> {
    pub(super) fn parse_file(&mut self) {
        let file = self.mark();
        self.parse_preamble();
        while !self.eof() {
            self.parse_top_level_declaration();
        }
        self.check_unclosed_comment();
        self.done(file, FILE);
    }

    fn check_unclosed_comment(&mut self) {
        if !matches!(self.builder.raw_back(1), BLOCK_COMMENT | KDOC) {
            return;
        }
        let text = self.builder.previous_text();
        if text.len() <= 2 || !text.ends_with("*/") {
            let marker = self.mark();
            self.builder.error_marker(marker, "Unclosed comment");
            self.builder.bind_start(marker, Binder::Last);
        }
    }

    pub(super) fn parse_script(&mut self) {
        let file = self.mark();
        self.parse_preamble();
        let script = self.mark();
        let block = self.mark();
        self.parse_statements(true);
        while !self.eof() {
            self.error_and_advance("Unexpected symbol", 1);
        }
        for (marker, kind) in [(block, BLOCK), (script, SCRIPT)] {
            self.done(marker, kind);
            self.builder.bind_start(marker, Binder::First);
            self.builder.bind_end(marker, Binder::Last);
        }
        self.done(file, FILE);
    }

    fn parse_preamble(&mut self) {
        let first = self.mark();
        self.parse_file_annotations(Mode::FileBeforePackage);
        let directive = self.mark();
        self.parse_modifiers(&EMPTY, false);
        if self.at(PACKAGE_KEYWORD) {
            self.advance();
            self.parse_package_name();
            self.discard(first);
            self.consume(SEMICOLON);
            self.done(directive, PACKAGE_DIRECTIVE);
        } else {
            self.rollback(first);
            self.parse_file_annotations(Mode::FileWithoutPackage);
            let directive = self.mark();
            self.done(directive, PACKAGE_DIRECTIVE);
            self.builder.bind_start(directive, Binder::Shebang);
        }
        self.parse_imports();
    }

    fn parse_package_name(&mut self) {
        let recovery = KindSet::new(&[DOT, EOL_OR_SEMICOLON]);
        let mut qualified = self.mark();
        let mut simple = true;
        loop {
            if self.builder.newline_before() {
                self.error_with_recovery(
                    "Package name must be a '.'-separated identifier list placed on a single line",
                    &recovery,
                );
                break;
            }
            if self.at(DOT) {
                self.advance();
                self.builder.error_marker(qualified, PACKAGE_NAME_MESSAGE);
                qualified = self.mark();
                continue;
            }
            let name = self.mark();
            let found = self.expect_or_recover(IDENTIFIER, PACKAGE_NAME_MESSAGE, &recovery);
            self.done_if(name, REFERENCE_EXPRESSION, found);
            if !simple {
                let outer = self.builder.precede(qualified);
                self.done(qualified, DOT_QUALIFIED_EXPRESSION);
                qualified = outer;
            }
            if !self.consume(DOT) {
                break;
            }
            if simple && !found {
                self.discard(qualified);
                qualified = self.mark();
            } else {
                simple = false;
            }
        }
        self.discard(qualified);
    }

    fn parse_imports(&mut self) {
        let list = self.mark();
        if !self.at(IMPORT_KEYWORD) {
            self.builder.bind_start(list, Binder::First);
        }
        while self.at(IMPORT_KEYWORD) {
            self.parse_import();
        }
        self.done(list, IMPORT_LIST);
    }

    fn close_import(&mut self, import: Marker, message: &'static str) -> bool {
        let newline = self.builder.newline_before();
        if newline {
            self.error(message);
            self.done(import, IMPORT_DIRECTIVE);
        }
        newline
    }

    fn parse_import(&mut self) {
        let import = self.mark();
        self.advance();
        if self.close_import(import, "Expecting qualified name") {
            return;
        }
        if !self.at(IDENTIFIER) {
            self.error_until(
                "Expecting qualified name",
                &KindSet::new(&[EOL_OR_SEMICOLON]),
            );
            self.done(import, IMPORT_DIRECTIVE);
            self.consume(SEMICOLON);
            return;
        }
        if !self.parse_import_name(import) || !self.parse_import_alias(import) {
            return;
        }
        self.consume(SEMICOLON);
        self.done(import, IMPORT_DIRECTIVE);
        self.builder.bind_end(import, Binder::TrailingComments);
    }

    fn parse_import_name(&mut self, import: Marker) -> bool {
        let mut qualified = self.mark();
        let first = self.mark();
        self.advance();
        self.done(first, REFERENCE_EXPRESSION);
        while self.at(DOT) && self.look_ahead(1) != MUL {
            self.advance();
            if self.close_import(import, "Import must be placed on a single line") {
                self.discard(qualified);
                return false;
            }
            let reference = self.mark();
            let found = self.expect_or_recover(
                IDENTIFIER,
                "Qualified name must be a '.'-separated identifier list",
                &KindSet::new(&[AS_KEYWORD, DOT, EOL_OR_SEMICOLON]),
            );
            self.done_if(reference, REFERENCE_EXPRESSION, found);
            let outer = self.builder.precede(qualified);
            self.done(qualified, DOT_QUALIFIED_EXPRESSION);
            qualified = outer;
        }
        self.discard(qualified);
        if self.consume(DOT) {
            self.advance();
            if self.at(AS_KEYWORD) {
                let alias = self.mark();
                self.advance();
                if self.close_import(import, "Expecting identifier") {
                    self.discard(alias);
                    return false;
                }
                self.consume(IDENTIFIER);
                self.done(alias, IMPORT_ALIAS);
                let error = self.builder.precede(alias);
                self.builder
                    .error_marker(error, "Cannot rename all imported items to one identifier");
            }
        }
        true
    }

    fn parse_import_alias(&mut self, import: Marker) -> bool {
        if !self.at(AS_KEYWORD) {
            return true;
        }
        let alias = self.mark();
        self.advance();
        if self.builder.newline_before() {
            self.done(alias, IMPORT_ALIAS);
            self.close_import(import, "Expecting identifier");
            return false;
        }
        self.expect_or_recover(
            IDENTIFIER,
            "Expecting identifier",
            &KindSet::new(&[SEMICOLON]),
        );
        self.done(alias, IMPORT_ALIAS);
        true
    }

    fn parse_top_level_declaration(&mut self) {
        if self.consume(SEMICOLON) {
            return;
        }
        let declaration = self.mark();
        let modifiers = self.parse_modifiers(&EMPTY, false);
        let mut kind = self.parse_common_declaration(modifiers, Name::Required, Place::Member);
        if kind.is_none() && self.at(LBRACE) {
            self.error("Expecting a top level declaration");
            self.parse_block(true);
            kind = Some(FUN);
        }
        if let Some(kind) = kind {
            self.done_declaration(declaration, kind, true);
            return;
        }
        if self.at(IMPORT_KEYWORD) {
            self.error("imports are only allowed in the beginning of file");
            self.parse_imports();
        } else {
            self.error_and_advance("Expecting a top level declaration", 1);
        }
        self.discard(declaration);
    }

    pub(super) fn parse_common_declaration(
        &mut self,
        modifiers: Modifiers,
        object_name: Name,
        place: Place,
    ) -> Option<Kind> {
        match self.kind() {
            CLASS_KEYWORD | INTERFACE_KEYWORD => {
                Some(self.parse_class(modifiers.enumeration, true))
            }
            FUN_KEYWORD => self.parse_function(false),
            VAL_KEYWORD | VAR_KEYWORD => Some(self.parse_property(place)),
            LPAR | LBRACKET => matches!(self.look_ahead(1), VAL_KEYWORD | VAR_KEYWORD)
                .then(|| self.parse_property(place)),
            TYPEALIAS_KEYWORD => Some(self.parse_type_alias()),
            OBJECT_KEYWORD => Some(self.parse_object(object_name, true)),
            IDENTIFIER if modifiers.enumeration && place == Place::Member => {
                Some(self.parse_class(true, false))
            }
            _ => None,
        }
    }

    fn parse_class(&mut self, enumeration: bool, keyword: bool) -> Kind {
        self.parse_class_or_object(ClassRules {
            object: false,
            name: Name::Required,
            optional_body: true,
            enumeration,
            keyword,
        })
    }

    pub(super) fn parse_object(&mut self, name: Name, optional_body: bool) -> Kind {
        self.parse_class_or_object(ClassRules {
            object: true,
            name,
            optional_body,
            enumeration: false,
            keyword: true,
        })
    }

    fn parse_type_alias(&mut self) -> Kind {
        self.advance();
        self.expect_or_recover(
            IDENTIFIER,
            "Type name expected",
            &TOP_LEVEL_DECLARATION_FIRST.or(KindSet::new(&[LT, EQ, SEMICOLON])),
        );
        self.parse_type_parameters(&TYPE_PARAMETER_RECOVERY);
        if self.at(WHERE_KEYWORD) {
            let error = self.mark();
            self.parse_type_constraints();
            self.builder
                .error_marker(error, "Type alias parameters can't have bounds");
        }
        self.expect_or_recover(
            EQ,
            "Expecting '='",
            &TOP_LEVEL_DECLARATION_FIRST.or(KindSet::new(&[SEMICOLON])),
        );
        self.parse_type();
        self.consume(SEMICOLON);
        TYPEALIAS
    }

    pub(super) fn parse_type_parameters(&mut self, recovery: &KindSet) -> bool {
        if !self.at(LT) {
            return false;
        }
        let list = self.mark();
        self.disable_newlines();
        self.advance();
        loop {
            if self.at(COMMA) {
                self.error_and_advance("Expecting type parameter declaration", 1);
            }
            self.parse_type_parameter();
            if !self.consume(COMMA) || self.at(GT) {
                break;
            }
        }
        self.expect_or_recover(GT, "Missing '>'", recovery);
        self.restore_newlines();
        self.done(list, TYPE_PARAMETER_LIST);
        true
    }

    fn parse_type_parameter(&mut self) {
        if self.at_set(&TYPE_PARAMETER_RECOVERY) {
            self.error("Type parameter declaration expected");
            return;
        }
        let parameter = self.mark();
        self.parse_modifiers(&KindSet::new(&[GT, COMMA, COLON]), false);
        self.expect_or_recover(IDENTIFIER, "Type parameter name expected", &EMPTY);
        if self.consume(COLON) {
            self.parse_type();
        }
        self.done(parameter, TYPE_PARAMETER);
    }

    pub(super) fn parse_guarded_type_constraints(&mut self, type_parameters: bool) {
        let error = self.mark();
        let constraints = self.parse_type_constraints();
        self.error_if(
            error,
            constraints && !type_parameters,
            "Type constraints are not allowed when no type parameters declared",
        );
    }

    fn parse_type_constraints(&mut self) -> bool {
        if !self.consume(WHERE_KEYWORD) {
            return false;
        }
        let list = self.mark();
        loop {
            if self.at(COMMA) {
                self.error_and_advance("Type constraint expected", 1);
            }
            self.parse_type_constraint();
            if !self.consume(COMMA) {
                break;
            }
        }
        self.done(list, TYPE_CONSTRAINT_LIST);
        true
    }

    fn parse_type_constraint(&mut self) {
        let constraint = self.mark();
        self.parse_annotations(Mode::Default);
        let reference = self.mark();
        let found = self.expect_or_recover(
            IDENTIFIER,
            "Expecting type parameter name",
            &TYPE_FIRST.or(KindSet::new(&[COLON, COMMA, LBRACE, RBRACE])),
        );
        self.done_if(reference, REFERENCE_EXPRESSION, found);
        self.expect_or_recover(
            COLON,
            "Expecting ':' before the upper bound",
            &TYPE_FIRST.or(KindSet::new(&[LBRACE, RBRACE])),
        );
        self.parse_type();
        self.done(constraint, TYPE_CONSTRAINT);
    }

    pub(super) fn parse_function(&mut self, anonymous_only: bool) -> Option<Kind> {
        self.advance();
        if self.at(RBRACE) {
            self.error("Function body expected");
            return Some(FUN);
        }
        let mut type_parameters =
            self.parse_type_parameters(&KindSet::new(&[LBRACKET, LBRACE, RBRACE, LPAR]));
        self.builder.push_joining(false);
        let receiver = self.parse_receiver(
            "Expecting '.' before a function name",
            &FUNCTION_NAME_FOLLOW,
        );
        if anonymous_only && self.at(IDENTIFIER) {
            self.builder.pop_joining();
            return None;
        }
        if !self.at_set(&FUNCTION_NAME_FOLLOW) && !self.accept(IDENTIFIER) {
            let message = if receiver {
                "Expecting function name"
            } else {
                "Expecting function name or receiver type"
            };
            self.error_with_recovery(message, &FUNCTION_NAME_RECOVERY);
        }
        self.builder.pop_joining();
        if self.at(LT) {
            self.parse_late_type_parameters(type_parameters);
            type_parameters = true;
        }
        if self.at(LPAR) {
            self.parse_value_parameters(false, false, &PARAMETERS_FOLLOW);
        } else {
            self.error("Expecting '('");
        }
        if self.consume(COLON) {
            self.parse_type();
        }
        let contract = self.parse_contract();
        self.parse_guarded_type_constraints(type_parameters);
        if !contract {
            self.parse_contract();
        }
        if !self.consume(SEMICOLON) && (self.at(EQ) || self.at(LBRACE)) {
            self.parse_function_body();
        }
        Some(FUN)
    }

    fn parse_late_type_parameters(&mut self, repeated: bool) {
        let error = self.mark();
        self.parse_type_parameters(&PARAMETERS_FOLLOW.or(KindSet::new(&[LPAR])));
        if !repeated {
            self.discard(error);
            return;
        }
        let end = self.builder.index();
        self.rollback(error);
        let error = self.mark();
        let count = end.saturating_sub(self.builder.index());
        self.advance_by(count);
        self.builder.error_marker(
            error,
            "Only one type parameter list is allowed for a function",
        );
    }

    pub(super) fn parse_receiver(&mut self, message: &'static str, follow: &KindSet) -> bool {
        let annotations = self.mark();
        let annotated = self.parse_annotations(Mode::Default);
        let dot = self.receiver_end();
        if !annotated {
            self.discard(annotations);
        } else if dot.is_some() {
            self.rollback(annotations);
        } else {
            self.builder
                .error_marker(annotations, "Annotations are not allowed in this position");
        }
        if dot.is_none() {
            return false;
        }
        let limit = self.builder.set_limit(dot);
        let by_clause = self.by_clause.take();
        self.parse_single_type();
        self.by_clause = by_clause;
        self.builder.set_limit(limit);
        if self.at_set(&RECEIVER_TERMINATORS) {
            self.advance();
        } else {
            self.error_with_recovery(message, follow);
        }
        true
    }

    fn receiver_end(&mut self) -> Option<u32> {
        let parenthesized = self.at(LPAR);
        let start = self.mark();
        let mut last = None;
        let mut angles = 0_i32;
        let mut others = [0_i32; 3];
        while !self.eof() {
            if angles == 0 && others == [0; 3] {
                if self.at_set(&RECEIVER_TERMINATORS) {
                    last = Some(self.builder.offset());
                    if parenthesized {
                        break;
                    }
                }
                if self.is_out_of_receiver(parenthesized) {
                    break;
                }
            }
            match self.kind() {
                LT => angles += 1,
                GT => angles -= 1,
                LPAR => others[0] += 1,
                RPAR => others[0] -= 1,
                LBRACE => others[1] += 1,
                RBRACE => others[1] -= 1,
                LBRACKET => others[2] += 1,
                RBRACKET => others[2] -= 1,
                _ => {}
            }
            self.advance();
        }
        self.rollback(start);
        last
    }

    fn is_out_of_receiver(&mut self, parenthesized: bool) -> bool {
        if self.at_set(&OUT_OF_RECEIVER) {
            return true;
        }
        if parenthesized {
            return !matches!(self.kind(), QUEST | LPAR | RPAR);
        }
        self.at(LPAR)
            || (self.at(IDENTIFIER)
                && !matches!(
                    self.look_ahead(1),
                    LT | DOT | SAFE_ACCESS | QUEST | ERROR_SAFE_ACCESS | OR
                ))
    }

    pub(super) fn parse_contract(&mut self) -> bool {
        if !self.consume(CONTRACT_KEYWORD) {
            return false;
        }
        let list = self.mark();
        self.expect(LBRACKET, "Expecting '['");
        self.enable_newlines();
        loop {
            if self.at(COMMA) {
                self.error_and_advance("Expecting a contract effect", 1);
            }
            if self.at(RBRACKET) {
                break;
            }
            let effect = self.mark();
            self.parse_expression();
            self.done(effect, CONTRACT_EFFECT);
            if !self.consume(COMMA) {
                break;
            }
        }
        self.expect(RBRACKET, "Expecting ']'");
        self.restore_newlines();
        self.done(list, CONTRACT_EFFECT_LIST);
        true
    }

    pub(super) fn parse_function_body(&mut self) {
        if self.at(LBRACE) {
            self.parse_block(true);
        } else if self.consume(EQ) {
            self.parse_expression();
            self.consume(SEMICOLON);
        } else {
            self.error("Expecting function body");
        }
    }

    pub(super) fn parse_block(&mut self, collapse: bool) {
        let block = self.mark();
        self.enable_newlines();
        let opened = self.expect(LBRACE, "Expecting '{' to open a block");
        if collapse && opened {
            self.skip_block();
            self.restore_newlines();
            self.builder.collapse(block, BLOCK);
        } else {
            self.parse_statements(false);
            self.expect(RBRACE, "Expecting '}'");
            self.restore_newlines();
            self.done(block, BLOCK);
        }
    }

    pub(super) fn skip_block(&mut self) {
        let end = self.builder.closing_brace(&self.closing);
        self.builder.jump(end);
    }
}
