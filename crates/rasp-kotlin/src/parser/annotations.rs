use super::Parser;
use super::sets::{
    ANNOTATION_TARGETS, CONTEXT_PARAMETERS_FOLLOW, EMPTY, MODIFIERS, PARAMETER_MODIFIER_STOP,
};
use crate::kind::{
    ALL_KEYWORD, ANNOTATION, ANNOTATION_ENTRY, ANNOTATION_TARGET, ARROW, AT, COLON, COMMA,
    COMPANION_KEYWORD, CONSTRUCTOR_CALLEE, CONTEXT_KEYWORD, CONTEXT_PARAMETER_LIST,
    CONTEXT_RECEIVER, DELEGATE_KEYWORD, ENUM_KEYWORD, EOF, FIELD_KEYWORD, FILE_ANNOTATION_LIST,
    FILE_KEYWORD, FUN_KEYWORD, GET_KEYWORD, GT, IDENTIFIER, IN_KEYWORD, INTERFACE_KEYWORD, Kind,
    KindSet, LBRACKET, LPAR, MODIFIER_LIST, OUT_KEYWORD, PARAM_KEYWORD, PROPERTY_KEYWORD, RBRACKET,
    RECEIVER_KEYWORD, RPAR, SET_KEYWORD, SETPARAM_KEYWORD, SUSPEND_KEYWORD, TYPE_REFERENCE,
    VAL_KEYWORD, VAR_KEYWORD, VARARG_KEYWORD,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Default,
    FileBeforePackage,
    FileWithoutPackage,
    Type,
    SpacedArguments,
    SpacedArgumentsWithoutContext,
    None,
}

impl Mode {
    const fn is_file(self) -> bool {
        matches!(self, Self::FileBeforePackage | Self::FileWithoutPackage)
    }

    const fn allows_context(self) -> bool {
        matches!(self, Self::Default | Self::SpacedArguments)
    }

    const fn is_spaced(self) -> bool {
        matches!(
            self,
            Self::SpacedArguments | Self::SpacedArgumentsWithoutContext
        )
    }

    const fn is_type(self) -> bool {
        matches!(self, Self::Type) || self.is_spaced()
    }
}

#[derive(Clone, Copy, Default)]
pub struct Modifiers {
    pub present: bool,
    pub enumeration: bool,
    pub companion: bool,
}

#[derive(Clone, Copy)]
struct ModifierRules<'s> {
    keywords: &'s KindSet,
    stop_before: &'s KindSet,
    local: bool,
}

const fn target_message(keyword: Kind) -> &'static str {
    match keyword {
        ALL_KEYWORD => "Expecting \"all:\" prefix for all annotations",
        FIELD_KEYWORD => "Expecting \"field:\" prefix for field annotations",
        GET_KEYWORD => "Expecting \"get:\" prefix for get annotations",
        SET_KEYWORD => "Expecting \"set:\" prefix for set annotations",
        PROPERTY_KEYWORD => "Expecting \"property:\" prefix for property annotations",
        RECEIVER_KEYWORD => "Expecting \"receiver:\" prefix for receiver annotations",
        PARAM_KEYWORD => "Expecting \"param:\" prefix for param annotations",
        SETPARAM_KEYWORD => "Expecting \"setparam:\" prefix for setparam annotations",
        DELEGATE_KEYWORD => "Expecting \"delegate:\" prefix for delegate annotations",
        _ => "Expecting \"file:\" prefix for file annotations",
    }
}

impl Parser<'_> {
    pub(super) fn parse_modifiers(&mut self, stop_before: &KindSet, local: bool) -> Modifiers {
        let rules = ModifierRules {
            keywords: &MODIFIERS,
            stop_before,
            local,
        };
        self.parse_modifier_list(Mode::Default, rules)
    }

    pub(super) fn parse_annotation_modifiers(&mut self, stop_before: &KindSet) {
        let rules = ModifierRules {
            keywords: &EMPTY,
            stop_before,
            local: false,
        };
        self.parse_modifier_list(Mode::Default, rules);
    }

    pub(super) fn parse_function_type_parameter_modifiers(&mut self) {
        let rules = ModifierRules {
            keywords: &KindSet::new(&[OUT_KEYWORD, VARARG_KEYWORD]),
            stop_before: &PARAMETER_MODIFIER_STOP,
            local: false,
        };
        self.parse_modifier_list(Mode::None, rules);
    }

    pub(super) fn parse_type_modifiers(&mut self) {
        let rules = ModifierRules {
            keywords: &KindSet::new(&[SUSPEND_KEYWORD]),
            stop_before: &EMPTY,
            local: false,
        };
        self.parse_modifier_list(Mode::Type, rules);
    }

    pub(super) fn parse_type_argument_modifiers(&mut self) {
        let rules = ModifierRules {
            keywords: &KindSet::new(&[IN_KEYWORD, OUT_KEYWORD]),
            stop_before: &KindSet::new(&[COMMA, COLON, GT]),
            local: false,
        };
        self.parse_modifier_list(Mode::None, rules);
    }

    fn parse_modifier_list(&mut self, mode: Mode, rules: ModifierRules<'_>) -> Modifiers {
        let list = self.mark();
        let mut found = Modifiers::default();
        self.parse_modifier_list_body(mode, rules, &mut found);
        self.done_if(list, MODIFIER_LIST, found.present);
        found
    }

    fn parse_modifier_list_body(
        &mut self,
        mut mode: Mode,
        rules: ModifierRules<'_>,
        found: &mut Modifiers,
    ) {
        while !self.eof() {
            if mode != Mode::None && self.at(AT) {
                let before = self.mark();
                if self.parse_annotation_or_list(mode) || mode.is_spaced() {
                    self.discard(before);
                } else {
                    self.rollback(before);
                    mode = if mode.allows_context() {
                        Mode::SpacedArguments
                    } else {
                        Mode::SpacedArgumentsWithoutContext
                    };
                }
            } else if mode.allows_context()
                && self.at(CONTEXT_KEYWORD)
                && self.look_ahead(1) == LPAR
            {
                let context = self.mark();
                if !self.parse_context_parameters(false) && rules.local {
                    self.rollback(context);
                    break;
                }
                self.discard(context);
            } else if !self.parse_modifier(rules, found) {
                break;
            }
            found.present = true;
        }
    }

    fn parse_modifier(&mut self, rules: ModifierRules<'_>, found: &mut Modifiers) -> bool {
        if !self.at_set(rules.keywords) {
            return false;
        }
        let next = self.look_ahead(1);
        let kind = self.kind();
        if (kind == FUN_KEYWORD && next != INTERFACE_KEYWORD)
            || next == EOF
            || rules.stop_before.contains(next)
        {
            return false;
        }
        found.enumeration |= kind == ENUM_KEYWORD;
        found.companion |= kind == COMPANION_KEYWORD;
        self.advance();
        true
    }

    pub(super) fn parse_context_parameters(&mut self, in_function_type: bool) -> bool {
        let list = self.mark();
        self.advance();
        let valid = if self.look_ahead(1) == RPAR {
            self.advance();
            self.error("Empty context parameter list");
            self.advance();
            false
        } else {
            self.parse_parameters(
                in_function_type,
                &CONTEXT_PARAMETERS_FOLLOW,
                &mut |parser: &mut Self| parser.parse_context_parameter(in_function_type),
            )
        };
        self.done(list, CONTEXT_PARAMETER_LIST);
        valid
    }

    fn parse_context_parameter(&mut self, in_function_type: bool) -> bool {
        if self.parse_value_parameter(true, true) {
            return true;
        }
        let receiver = self.mark();
        if !in_function_type && self.at_label_definition() {
            self.parse_label_definition();
        }
        self.parse_type();
        self.done(receiver, CONTEXT_RECEIVER);
        in_function_type
    }

    pub(super) fn parse_file_annotations(&mut self, mode: Mode) {
        let list = self.mark();
        let present = self.parse_annotations(mode);
        self.done_if(list, FILE_ANNOTATION_LIST, present);
    }

    pub(super) fn parse_annotations(&mut self, mode: Mode) -> bool {
        if !self.parse_annotation_or_list(mode) {
            return false;
        }
        while self.parse_annotation_or_list(mode) {}
        true
    }

    fn parse_annotation_or_list(&mut self, mode: Mode) -> bool {
        if !self.at(AT) {
            return false;
        }
        let next = self.builder.raw_forward(1);
        let mut start = next;
        let mut targeted = false;
        if (next == IDENTIFIER || ANNOTATION_TARGETS.contains(next)) && self.look_ahead(2) == COLON
        {
            start = self.look_ahead(3);
            targeted = true;
        } else if self.look_ahead(1) == COLON {
            start = self.look_ahead(2);
            targeted = true;
        }
        if start == IDENTIFIER {
            return self.parse_annotation(mode);
        }
        if start == LBRACKET {
            return self.parse_annotation_list(mode);
        }
        if targeted {
            let count = if self.look_ahead(1) == COLON { 2 } else { 3 };
            self.error_and_advance("Expected annotation identifier after ':'", count);
        } else {
            self.error_and_advance("Expected annotation identifier after '@'", 1);
        }
        true
    }

    fn parse_annotation_list(&mut self, mode: Mode) -> bool {
        let annotation = self.mark();
        self.disable_newlines();
        self.advance();
        if !self.parse_annotation_target(mode) {
            self.rollback(annotation);
            self.restore_newlines();
            return false;
        }
        self.advance();
        if !self.at(IDENTIFIER) && !self.at(AT) {
            self.error("Expecting a list of annotations");
        }
        while !self.builder.has_failed() {
            if self.at(AT) {
                self.error_and_advance("No '@' needed in annotation list", 1);
                continue;
            }
            if !self.at(IDENTIFIER) {
                break;
            }
            self.parse_annotation(Mode::Default);
            while self.at(COMMA) {
                self.error_and_advance("No commas needed to separate annotations", 1);
            }
        }
        self.expect(RBRACKET, "Expecting ']' to close the annotation list");
        self.restore_newlines();
        self.done(annotation, ANNOTATION);
        true
    }

    fn parse_annotation_target(&mut self, mode: Mode) -> bool {
        const MESSAGE: &str = "Expected annotation target before ':'";
        if self.at(COLON) {
            self.error_and_advance(MESSAGE, 1);
            return true;
        }
        let target = if self.at_set(&ANNOTATION_TARGETS) {
            self.kind()
        } else {
            EOF
        };
        let colon = self.look_ahead(1) == COLON;
        if mode == Mode::FileWithoutPackage && !(target == FILE_KEYWORD && colon) {
            return false;
        }
        if colon && target == EOF && self.at(IDENTIFIER) {
            self.error_and_advance(MESSAGE, 1);
            self.advance();
        } else if target != EOF {
            self.parse_target_keyword(target);
        } else if mode.is_file() {
            self.parse_target_keyword(FILE_KEYWORD);
        }
        true
    }

    fn parse_target_keyword(&mut self, keyword: Kind) {
        let target = self.mark();
        if self.accept(keyword) {
            self.done(target, ANNOTATION_TARGET);
        } else {
            self.error(target_message(keyword));
            self.discard(target);
        }
        if !self.accept(COLON) {
            self.error_with_recovery(
                target_message(keyword),
                &KindSet::new(&[IDENTIFIER, RBRACKET, LBRACKET]),
            );
        }
    }

    fn parse_annotation(&mut self, mode: Mode) -> bool {
        let annotation = self.mark();
        if self.at(AT) {
            self.advance();
            if !self.parse_annotation_target(mode) {
                self.rollback(annotation);
                return false;
            }
        }
        let callee = self.mark();
        let reference = self.mark();
        self.parse_user_type();
        self.done(reference, TYPE_REFERENCE);
        self.done(callee, CONSTRUCTOR_CALLEE);
        self.parse_type_arguments();
        let mut complete = true;
        if self.at(LPAR)
            && !matches!(self.look_ahead(1), VAL_KEYWORD | VAR_KEYWORD)
            && !(mode.is_spaced() && self.after_trivia())
        {
            self.parse_value_arguments();
            complete = !mode.is_type() || (self.last_token() == RPAR && !self.at(ARROW));
        }
        self.done(annotation, ANNOTATION_ENTRY);
        complete
    }
}
