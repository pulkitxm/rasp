use super::Parser;
use super::declarations::{ClassRules, Name, Place};
use super::sets::{
    ACCESSOR_FIRST_OR_PROPERTY_END, CLASS_NAME_RECOVERY, DECLARATION_FIRST,
    DESTRUCTURING_NAME_FOLLOW, DESTRUCTURING_RECOVERY, EMPTY, PROPERTY_NAME_FOLLOW,
    PROPERTY_NAME_RECOVERY, TYPE_PARAMETER_RECOVERY, VALUE_ARGUMENTS_RECOVERY,
};
use crate::kind::{
    BACKING_FIELD, BY_KEYWORD, CLASS, CLASS_BODY, CLASS_INITIALIZER, COLON, COMMA, COMPANION_BLOCK,
    COMPANION_KEYWORD, CONSTRUCTOR_CALLEE, CONSTRUCTOR_DELEGATION_CALL,
    CONSTRUCTOR_DELEGATION_REFERENCE, CONSTRUCTOR_KEYWORD, DELEGATED_SUPER_TYPE_ENTRY,
    DESTRUCTURING_DECLARATION, DESTRUCTURING_DECLARATION_ENTRY, ENUM_ENTRY,
    ENUM_ENTRY_SUPERCLASS_REFERENCE_EXPRESSION, EOF, EOL_OR_SEMICOLON, EQ, FIELD_KEYWORD, FUN,
    GET_KEYWORD, IDENTIFIER, INIT_KEYWORD, INITIALIZER_LIST, Kind, KindSet, LBRACE, LBRACKET, LPAR,
    OBJECT_DECLARATION, PRIMARY_CONSTRUCTOR, PROPERTY, PROPERTY_ACCESSOR, PROPERTY_DELEGATE,
    RBRACE, RBRACKET, RPAR, SECONDARY_CONSTRUCTOR, SEMICOLON, SET_KEYWORD, SUPER_KEYWORD,
    SUPER_TYPE_CALL_ENTRY, SUPER_TYPE_ENTRY, SUPER_TYPE_LIST, THIS_KEYWORD, TYPE_REFERENCE,
    USER_TYPE, VAL_KEYWORD, VALUE_PARAMETER, VALUE_PARAMETER_LIST,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Destructuring {
    Short,
    Full,
    ValuesOnly,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EnumEntry {
    Failed,
    Last,
    Comma,
    Semicolon,
}

impl Parser<'_> {
    pub(super) fn parse_class_or_object(&mut self, rules: ClassRules) -> Kind {
        if rules.keyword {
            self.advance();
        } else {
            self.error("'class' keyword is expected after 'enum'");
        }
        if rules.name == Name::Required {
            self.expect_or_recover(IDENTIFIER, "Name expected", &CLASS_NAME_RECOVERY);
        } else if self.at(IDENTIFIER) {
            if rules.name == Name::Prohibited {
                self.error_and_advance("An object expression cannot bind a name", 1);
            } else {
                self.advance();
            }
        }
        let type_parameters = self.parse_type_parameters(&TYPE_PARAMETER_RECOVERY);
        let kind = if rules.object {
            OBJECT_DECLARATION
        } else {
            CLASS
        };
        if !self.parse_primary_constructor() {
            return kind;
        }
        if self.consume(COLON) {
            self.parse_super_types();
        }
        if rules.object {
            let before = self.builder.offset();
            let error = self.mark();
            self.parse_guarded_type_constraints(type_parameters);
            let moved = before != self.builder.offset();
            self.error_if(error, moved, "Where clause is not allowed for objects");
        } else {
            self.parse_guarded_type_constraints(type_parameters);
        }
        if self.at(LBRACE) {
            if rules.enumeration {
                self.parse_enum_body();
            } else {
                self.parse_class_body();
            }
        } else if !rules.optional_body {
            let body = self.mark();
            self.error("Expecting a class body");
            self.done(body, CLASS_BODY);
        }
        kind
    }

    fn parse_primary_constructor(&mut self) -> bool {
        let before = self.mark();
        let constructor = self.mark();
        let modifiers = self.parse_modifiers(&EMPTY, false).present;
        let expected = KindSet::new(&[LPAR, LBRACE, COLON, CONSTRUCTOR_KEYWORD]);
        if modifiers && !self.at_set(&expected) {
            self.rollback(before);
            return false;
        }
        self.discard(before);
        let keyword = self.consume(CONSTRUCTOR_KEYWORD);
        if self.at(LPAR) {
            self.parse_value_parameters(false, true, &KindSet::new(&[LBRACE, RBRACE]));
            self.done(constructor, PRIMARY_CONSTRUCTOR);
        } else if modifiers || keyword {
            self.done(constructor, PRIMARY_CONSTRUCTOR);
            self.error(if keyword {
                "Expecting primary constructor parameter list"
            } else {
                "Expecting 'constructor' keyword"
            });
        } else {
            self.discard(constructor);
        }
        true
    }

    fn parse_enum_body(&mut self) {
        let body = self.mark();
        self.enable_newlines();
        self.advance();
        if !self.parse_enum_entries() && !self.at(RBRACE) {
            self.error("Expecting ';' after the last enum entry or '}' to close enum class body");
        }
        self.parse_members();
        self.expect(RBRACE, "Expecting '}' to close enum class body");
        self.restore_newlines();
        self.done(body, CLASS_BODY);
    }

    fn parse_enum_entries(&mut self) -> bool {
        while !self.eof() && !self.at(RBRACE) {
            match self.parse_enum_entry() {
                EnumEntry::Failed => return self.consume(SEMICOLON),
                EnumEntry::Last => return false,
                EnumEntry::Comma => {}
                EnumEntry::Semicolon => return true,
            }
        }
        false
    }

    fn parse_enum_entry(&mut self) -> EnumEntry {
        let entry = self.mark();
        self.parse_modifiers(
            &KindSet::new(&[COMMA, SEMICOLON, RBRACE, LPAR, LBRACE]),
            false,
        );
        if self.at_set(&KindSet::new(&[CONSTRUCTOR_KEYWORD, INIT_KEYWORD])) || !self.at(IDENTIFIER)
        {
            self.rollback(entry);
            return EnumEntry::Failed;
        }
        self.advance();
        if self.at(LPAR) {
            self.parse_enum_entry_arguments();
        }
        if self.at(LBRACE) {
            self.parse_class_body();
        }
        let comma = self.consume(COMMA);
        let semicolon = self.consume(SEMICOLON);
        self.done_declaration(entry, ENUM_ENTRY, true);
        if semicolon {
            EnumEntry::Semicolon
        } else if comma {
            EnumEntry::Comma
        } else {
            EnumEntry::Last
        }
    }

    fn parse_enum_entry_arguments(&mut self) {
        let list = self.mark();
        let call = self.mark();
        let markers = [self.mark(), self.mark(), self.mark(), self.mark()];
        let kinds = [
            CONSTRUCTOR_CALLEE,
            TYPE_REFERENCE,
            USER_TYPE,
            ENUM_ENTRY_SUPERCLASS_REFERENCE_EXPRESSION,
        ];
        for (marker, kind) in markers.into_iter().zip(kinds).rev() {
            self.done(marker, kind);
        }
        self.parse_value_arguments();
        self.done(call, SUPER_TYPE_CALL_ENTRY);
        self.done(list, INITIALIZER_LIST);
    }

    fn parse_class_body(&mut self) {
        let body = self.mark();
        self.enable_newlines();
        if self.expect(LBRACE, "Expecting a class body") {
            self.parse_members();
            self.expect(RBRACE, "Missing '}");
        }
        self.restore_newlines();
        self.done(body, CLASS_BODY);
    }

    fn parse_members(&mut self) {
        while !self.eof() && !self.at(RBRACE) {
            if self.descend() {
                self.parse_member();
            }
            self.ascend();
        }
    }

    fn parse_member(&mut self) {
        if self.consume(SEMICOLON) {
            return;
        }
        let member = self.mark();
        let companion_block = self.at(COMPANION_KEYWORD) && self.look_ahead(1) == LBRACE;
        let modifiers = self.parse_modifiers(&EMPTY, false);
        let kind = if companion_block {
            self.parse_class_body();
            Some(COMPANION_BLOCK)
        } else {
            let name = if modifiers.companion {
                Name::Allowed
            } else {
                Name::Required
            };
            self.parse_common_declaration(modifiers, name, Place::Member)
                .or_else(|| self.parse_member_rest())
        };
        if let Some(kind) = kind {
            self.done_declaration(member, kind, true);
        } else {
            self.error_with_recovery("Expecting member declaration", &EMPTY);
            self.discard(member);
        }
    }

    fn parse_member_rest(&mut self) -> Option<Kind> {
        if self.consume(INIT_KEYWORD) {
            if self.at(LBRACE) {
                self.parse_block(true);
            } else {
                let marker = self.mark();
                self.builder
                    .error_marker(marker, "Expecting '{' after 'init'");
            }
            Some(CLASS_INITIALIZER)
        } else if self.consume(CONSTRUCTOR_KEYWORD) {
            self.parse_secondary_constructor();
            Some(SECONDARY_CONSTRUCTOR)
        } else if self.at(LBRACE) {
            self.error("Expecting member declaration");
            self.parse_block(true);
            Some(FUN)
        } else {
            None
        }
    }

    fn parse_secondary_constructor(&mut self) {
        if self.at(LPAR) {
            self.parse_value_parameters(false, true, &VALUE_ARGUMENTS_RECOVERY);
        } else {
            self.error_with_recovery(
                "Expecting '('",
                &VALUE_ARGUMENTS_RECOVERY.or(KindSet::new(&[COLON])),
            );
        }
        if self.consume(COLON) {
            self.parse_constructor_delegation();
        } else {
            let call = self.mark();
            let reference = self.mark();
            self.done(reference, CONSTRUCTOR_DELEGATION_REFERENCE);
            self.done(call, CONSTRUCTOR_DELEGATION_CALL);
        }
        if self.at(LBRACE) {
            self.parse_block(true);
        }
    }

    fn parse_constructor_delegation(&mut self) {
        let call = self.mark();
        if matches!(self.kind(), THIS_KEYWORD | SUPER_KEYWORD) {
            let reference = self.mark();
            self.advance();
            self.done(reference, CONSTRUCTOR_DELEGATION_REFERENCE);
            self.parse_value_arguments();
        } else {
            self.error("Expecting a 'this' or 'super' constructor call");
            if self.at(LPAR) {
                self.parse_value_arguments();
            } else {
                let callee = self.mark();
                self.advance();
                self.parse_value_arguments();
                if self.at(LBRACE) {
                    self.discard(callee);
                } else {
                    self.rollback(callee);
                }
            }
        }
        self.done(call, CONSTRUCTOR_DELEGATION_CALL);
    }

    fn parse_super_types(&mut self) {
        let list = self.mark();
        loop {
            if self.at(COMMA) {
                self.error_and_advance("Expecting a delegation specifier", 1);
                continue;
            }
            self.parse_super_type();
            if !self.consume(COMMA) {
                break;
            }
        }
        self.done(list, SUPER_TYPE_LIST);
    }

    fn parse_super_type(&mut self) {
        let entry = self.mark();
        let callee = self.mark();
        self.parse_type();
        let kind = if self.at(BY_KEYWORD) {
            self.discard(callee);
            self.advance();
            let outer = self.by_clause.replace(self.builder.newlines_depth());
            self.parse_expression();
            self.by_clause = outer;
            DELEGATED_SUPER_TYPE_ENTRY
        } else if self.at(LPAR) {
            self.done(callee, CONSTRUCTOR_CALLEE);
            self.parse_value_arguments();
            SUPER_TYPE_CALL_ENTRY
        } else {
            self.discard(callee);
            SUPER_TYPE_ENTRY
        };
        self.done(entry, kind);
    }

    pub(super) fn parse_property(&mut self, place: Place) -> Kind {
        let short = self.at_property_keyword();
        if short {
            self.advance();
        }
        let type_parameters =
            self.parse_type_parameters(&KindSet::new(&[IDENTIFIER, EQ, COLON, SEMICOLON]));
        self.builder.push_joining(false);
        let receiver_marker = self.mark();
        let receiver = self.parse_receiver(
            "Expecting '.' before a property name",
            &PROPERTY_NAME_FOLLOW,
        );
        let multiple = self.at(LPAR) || self.at(LBRACKET);
        self.error_if(
            receiver_marker,
            multiple && receiver,
            "Receiver type is not allowed on a destructuring declaration",
        );
        let name_on_next_line = self.builder.newline_before() || self.eof();
        let before_name = self.mark();
        if multiple {
            self.parse_property_destructuring(short, place);
        } else if !self.accept(IDENTIFIER) {
            let message = if receiver {
                "Expecting property name"
            } else {
                "Expecting property name or receiver type"
            };
            self.error_with_recovery(message, &PROPERTY_NAME_RECOVERY);
        }
        self.builder.pop_joining();
        let typed = self.at(COLON);
        if typed {
            let marker = self.mark();
            self.advance();
            self.parse_type();
            self.error_if(
                marker,
                multiple,
                "Type annotations are not allowed on destructuring declarations",
            );
        }
        self.parse_guarded_type_constraints(type_parameters);
        let kind = if multiple {
            DESTRUCTURING_DECLARATION
        } else {
            PROPERTY
        };
        if !self.parse_initializer() && name_on_next_line && !typed && !receiver {
            if !multiple || short {
                self.rollback(before_name);
                self.error("Expecting property name or receiver type");
            } else {
                self.discard(before_name);
            }
            return kind;
        }
        self.discard(before_name);
        if place != Place::Local && !multiple {
            self.parse_accessors();
        }
        kind
    }

    fn parse_property_destructuring(&mut self, short: bool, place: Place) {
        let marker = self.mark();
        let (follow, mode) = if short {
            (&PROPERTY_NAME_FOLLOW, Destructuring::Short)
        } else {
            (&DESTRUCTURING_NAME_FOLLOW, Destructuring::Full)
        };
        self.parse_destructuring(follow, &DESTRUCTURING_RECOVERY, mode);
        self.error_if(
            marker,
            place == Place::Member,
            "Destructuring declarations are only allowed for local variables/values",
        );
    }

    fn parse_initializer(&mut self) -> bool {
        if self.at(BY_KEYWORD) {
            let delegate = self.mark();
            self.advance();
            self.parse_expression();
            self.done(delegate, PROPERTY_DELEGATE);
            return true;
        }
        let found = self.consume(EQ);
        if found {
            self.parse_expression();
        }
        found
    }

    fn parse_accessors(&mut self) {
        self.enable_newlines();
        let ended = self.consume(SEMICOLON) && self.builder.newline_before();
        self.restore_newlines();
        if ended {
            return;
        }
        let mut found = [EOF; 3];
        while let Some(kind) = self.parse_accessor(&found) {
            if let Some(slot) = found.iter_mut().find(|slot| **slot == EOF) {
                *slot = kind;
            }
        }
        if self.at_set(&KindSet::new(&[EOL_OR_SEMICOLON, RBRACE])) {
            self.consume(SEMICOLON);
        } else if self.last_token() != SEMICOLON {
            self.error_until(
                "Property getter or setter expected",
                &DECLARATION_FIRST.or(KindSet::new(&[EOL_OR_SEMICOLON, LBRACE, RBRACE])),
            );
        }
    }

    fn parse_accessor(&mut self, found: &[Kind]) -> Option<Kind> {
        let accessor = self.mark();
        self.parse_modifiers(&EMPTY, false);
        let kind = [GET_KEYWORD, SET_KEYWORD, FIELD_KEYWORD]
            .into_iter()
            .find(|kind| self.at(*kind))
            .filter(|kind| !found.contains(kind));
        let Some(kind) = kind else {
            self.rollback(accessor);
            return None;
        };
        self.advance();
        if kind == FIELD_KEYWORD {
            if self.consume(COLON) {
                self.parse_type();
            }
            if self.consume(EQ) {
                self.parse_expression();
                self.consume(SEMICOLON);
            }
            self.done_declaration(accessor, BACKING_FIELD, true);
            return Some(kind);
        }
        if !self.at(LPAR) {
            if self.at_set(&ACCESSOR_FIRST_OR_PROPERTY_END) {
                self.done_declaration(accessor, PROPERTY_ACCESSOR, true);
                return Some(kind);
            }
            self.error_until(
                "Accessor body expected",
                &ACCESSOR_FIRST_OR_PROPERTY_END.or(KindSet::new(&[LBRACE, LPAR, EQ])),
            );
        }
        self.parse_accessor_parameters(kind == SET_KEYWORD);
        if self.consume(COLON) {
            self.parse_type();
        }
        self.parse_contract();
        self.parse_function_body();
        self.done_declaration(accessor, PROPERTY_ACCESSOR, true);
        Some(kind)
    }

    fn parse_accessor_parameters(&mut self, setter: bool) {
        self.disable_newlines();
        let list = self.mark();
        self.expect_or_recover(
            LPAR,
            "Expecting '('",
            &KindSet::new(&[RPAR, IDENTIFIER, COLON, LBRACE, EQ]),
        );
        if setter {
            let parameter = self.mark();
            self.parse_modifiers(&KindSet::new(&[COMMA, COLON, RPAR]), false);
            self.expect_or_recover(
                IDENTIFIER,
                "Expecting parameter name",
                &KindSet::new(&[RPAR, COLON, LBRACE, EQ]),
            );
            if self.consume(COLON) {
                self.parse_type();
            }
            self.done(parameter, VALUE_PARAMETER);
            self.consume(COMMA);
        }
        if !self.at(RPAR) {
            self.error_until(
                "Expecting ')'",
                &KindSet::new(&[RPAR, COLON, LBRACE, RBRACE, EQ, EOL_OR_SEMICOLON]),
            );
        }
        self.consume(RPAR);
        self.done(list, VALUE_PARAMETER_LIST);
        self.restore_newlines();
    }

    pub(super) fn parse_destructuring(
        &mut self,
        follow: &KindSet,
        recovery: &KindSet,
        mode: Destructuring,
    ) {
        self.disable_newlines();
        let (closing, message) = if self.at(LPAR) {
            (RPAR, "Expecting ')'")
        } else {
            (RBRACKET, "Expecting ']'")
        };
        self.advance();
        if !self.at_set(follow) {
            loop {
                if self.at(COMMA) {
                    self.error_and_advance("Expecting a name", 1);
                } else if self.at(closing) {
                    self.error("Expecting a name");
                    break;
                }
                self.parse_destructuring_entry(follow, recovery, (mode, closing));
                if !self.consume(COMMA) || self.at(closing) {
                    break;
                }
            }
        }
        self.expect_or_recover(closing, message, follow);
        self.restore_newlines();
    }

    fn parse_destructuring_entry(
        &mut self,
        follow: &KindSet,
        recovery: &KindSet,
        (mode, closing): (Destructuring, Kind),
    ) {
        let entry = self.mark();
        match mode {
            Destructuring::Full => {
                if self.at_property_keyword() {
                    self.advance();
                } else {
                    self.error_with_recovery("Expecting val or var keyword", recovery);
                }
            }
            Destructuring::ValuesOnly => {
                if !self.consume(VAL_KEYWORD) {
                    self.error_with_recovery("Expecting val keyword", recovery);
                }
            }
            Destructuring::Short => {
                self.parse_modifiers(&KindSet::new(&[COMMA, RPAR, RBRACKET, COLON, EQ]), false);
            }
        }
        self.expect_or_recover(IDENTIFIER, "Expecting a name", recovery);
        if self.consume(COLON) {
            self.parse_type_or_recover(follow);
        }
        if closing == RPAR && self.consume(EQ) {
            self.parse_simple_name();
        }
        self.done(entry, DESTRUCTURING_DECLARATION_ENTRY);
    }
}
