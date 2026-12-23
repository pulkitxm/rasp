use super::{MARKERS, SHORT_MARKER, annotations, is_marked};
use crate::ast::{Class, ClassKind, Data, Flags, Id, Method, Variable};
use crate::lint::{File, Finding};
use crate::token::TokenKind;

const METHOD_NAME: &str = "Write a method name in lowerCamelCase";
const TEST_MARKERS: [&str; 9] = [
    "Test",
    "ParameterizedTest",
    "RepeatedTest",
    "TestFactory",
    "org.junit.Test",
    "org.junit.jupiter.api.Test",
    "org.junit.jupiter.api.RepeatedTest",
    "org.junit.jupiter.api.TestFactory",
    "org.junit.jupiter.params.ParameterizedTest",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Field,
    Local,
    Resource,
    Parameter,
    Lambda,
    BareLambda,
    Catch,
    Pattern,
    Component,
}

fn camel(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes
            .next()
            .is_none_or(|second| second.is_ascii_lowercase() || second.is_ascii_digit())
        && bytes.all(|byte| byte.is_ascii_alphanumeric())
}

fn camel_or_unnamed(name: &str) -> bool {
    name == "_" || camel(name)
}

fn without_numbers(name: &str) -> &str {
    let mut rest = name;
    while let Some((head, tail)) = rest.rsplit_once('_')
        && !tail.is_empty()
        && tail.bytes().all(|byte| byte.is_ascii_digit())
        && head.ends_with(|last: char| last.is_ascii_digit())
    {
        rest = head;
    }
    rest
}

fn local(name: &str) -> bool {
    let bytes = name.as_bytes();
    let digit = |at: Option<usize>| {
        at.and_then(|at| bytes.get(at))
            .is_some_and(u8::is_ascii_digit)
    };
    let numbers_joined = bytes
        .iter()
        .enumerate()
        .filter(|(_, byte)| **byte == b'_')
        .all(|(at, _)| digit(at.checked_sub(1)) && digit(at.checked_add(1)));
    name == "_" || (numbers_joined && camel(&name.replace('_', "")))
}

fn word(name: &str) -> bool {
    name.len() > 1 && camel(name)
}

fn numbered_word(name: &str) -> bool {
    word(without_numbers(name))
}

fn method_name(name: &str) -> bool {
    numbered_word(name) && !has_abbreviation(name)
}

fn test_name(name: &str) -> bool {
    without_numbers(name).split('_').all(word)
}

fn upper_camel(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_uppercase())
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn type_parameter(name: &str) -> bool {
    let is_words = |name: &str| {
        let bytes = name.as_bytes();
        bytes.len() > 1
            && upper_camel(name)
            && !bytes.last().is_some_and(u8::is_ascii_uppercase)
            && !has_abbreviation(name)
    };
    match name.as_bytes() {
        [first] | [first, b'0'..=b'9' | b'T'] => first.is_ascii_uppercase(),
        _ => name.strip_suffix('T').is_some_and(is_words),
    }
}

fn has_abbreviation(name: &str) -> bool {
    let mut before = false;
    name.chars().any(|c| {
        let upper = c.is_uppercase() && c.len_utf16() == 1;
        let pair = before && upper;
        before = upper;
        pair
    })
}

fn joined_words(name: &str) -> bool {
    let ends_in_digit = |part: &str| part.ends_with(|last: char| last.is_ascii_digit());
    let mut parts = without_numbers(name).split('_').rev();
    let is_last = parts.next().is_some_and(word);
    is_last && parts.all(|part| word(part) && !ends_in_digit(part)) && !has_abbreviation(name)
}

struct Names<'f, 's> {
    file: &'f File<'s>,
    found: &'f mut Vec<Finding>,
}

impl Names<'_, '_> {
    fn report(&mut self, rule: &'static str, name: &str, message: &str) {
        if let Some(at) = self.file.offset_of(name) {
            let message = format!("{message}: `{name}`");
            self.found.push(self.file.token_finding(rule, at, message));
        }
    }

    fn abbreviation(&mut self, name: &str) {
        if has_abbreviation(name) {
            let message = "Write an abbreviation in a name like a word, with one capital letter";
            self.report("AbbreviationAsWordInName", name, message);
        }
    }

    fn type_parameters(&mut self, rule: &'static str, params: &[Id]) {
        for id in params {
            if let Data::TypeParameter { name, .. } = self.file.data(*id)
                && !type_parameter(name)
            {
                let message =
                    "Name a type variable with one capital letter, or as a class name and `T`";
                self.report(rule, name, message);
            }
        }
    }

    fn class(&mut self, class: &Class<'_>) {
        if class.kind == ClassKind::Implicit || class.name.is_empty() {
            return;
        }
        let valid = match class.kind {
            ClassKind::Class => upper_camel(without_numbers(class.name)),
            _ => upper_camel(class.name),
        };
        if !valid {
            self.report(
                "TypeName",
                class.name,
                "Write a type name in UpperCamelCase",
            );
        }
        self.abbreviation(class.name);
        let rule = match class.kind {
            ClassKind::Record => "RecordTypeParameterName",
            ClassKind::Interface => "InterfaceTypeParameterName",
            _ => "ClassTypeParameterName",
        };
        self.type_parameters(rule, &class.type_params);
        for id in &class.record_components {
            self.variable(*id, Role::Component);
        }
    }

    fn method(&mut self, method: &Method<'_>, owner: ClassKind) {
        if !method.constructor {
            self.type_parameters("MethodTypeParameterName", &method.type_params);
        }
        for id in &method.params {
            self.variable(*id, Role::Parameter);
        }
        if method.constructor {
            return;
        }
        let in_annotation = owner == ClassKind::Annotation;
        if in_annotation || !is_marked(self.file, method.modifiers, &[SHORT_MARKER]) {
            self.abbreviation(method.name);
        }
        if in_annotation || is_marked(self.file, method.modifiers, &MARKERS) {
            return;
        }
        let valid = if self.is_test(method.modifiers) {
            test_name(method.name)
        } else {
            method_name(method.name)
        };
        if !valid {
            self.report("GoogleMethodName", method.name, METHOD_NAME);
        }
    }

    fn strict_method(&mut self, method: &Method<'_>) {
        let is_test = is_marked(self.file, method.modifiers, &TEST_MARKERS);
        let is_valid = method_name(method.name) || (is_test && joined_words(method.name));
        if !method.constructor && !is_valid && !is_marked(self.file, method.modifiers, &MARKERS) {
            self.report("GoogleMethodName", method.name, METHOD_NAME);
        }
    }

    fn is_test(&self, modifiers: Id) -> bool {
        annotations(self.file, modifiers).iter().any(|id| {
            let node = &self.file.ast[*id];
            self.file.tokens(node.start, node.end).iter().any(|token| {
                token.kind == TokenKind::Identifier && self.file.token_text(*token).contains("Test")
            })
        })
    }

    #[expect(
        clippy::similar_names,
        reason = "the names follow the terms of the grammar"
    )]
    fn variable(&mut self, id: Id, role: Role) {
        let Data::Variable(variable) = self.file.data(id) else {
            return;
        };
        let name = variable.name;
        let (rule, valid) = match role {
            Role::Field => return,
            Role::Resource => ("LocalFinalVariableName", local(name)),
            Role::Local if self.has(variable, Flags::FINAL) => {
                ("LocalFinalVariableName", local(name))
            }
            Role::Local => ("LocalVariableName", local(name)),
            Role::Parameter => ("ParameterName", camel(name)),
            Role::Lambda | Role::BareLambda => ("LambdaParameterName", camel_or_unnamed(name)),
            Role::Catch => ("CatchParameterName", camel_or_unnamed(name)),
            Role::Pattern => ("PatternVariableName", camel_or_unnamed(name)),
            Role::Component => ("RecordComponentName", camel(name)),
        };
        if !valid {
            self.report(rule, name, "Write a variable name in lowerCamelCase");
        }
        if role == Role::Catch && self.has(variable, Flags::FINAL) && !local(name) {
            let message = "Write a variable name in lowerCamelCase";
            self.report("LocalFinalVariableName", name, message);
        }
        if !matches!(role, Role::Resource | Role::BareLambda) {
            self.abbreviation(name);
        }
    }

    fn field(&mut self, variable: &Variable<'_>, owner: ClassKind) {
        if variable.enum_constant
            || matches!(owner, ClassKind::Interface | ClassKind::Annotation)
            || self.has(variable, Flags::STATIC)
        {
            return;
        }
        if !numbered_word(variable.name) {
            let message = "Write a field name in lowerCamelCase, two characters or more";
            self.report("GoogleNonConstantFieldName", variable.name, message);
        }
        self.abbreviation(variable.name);
    }

    fn has(&self, variable: &Variable<'_>, flag: Flags) -> bool {
        matches!(self.file.data(variable.modifiers),
            Data::Modifiers { flags, .. } if flags.contains(flag))
    }
}

pub(in super::super) fn method_names(file: &File<'_>, found: &mut Vec<Finding>) {
    let mut names = Names { file, found };
    for (_, node) in file.nodes() {
        let Data::Class(class) = &node.data else {
            continue;
        };
        if class.kind == ClassKind::Annotation {
            continue;
        }
        for member in &class.members {
            if let Data::Method(method) = file.data(*member) {
                names.strict_method(method);
            }
        }
    }
}

fn role(file: &File<'_>, id: Id) -> Role {
    match file.parent(id).map(|parent| (parent, file.data(parent))) {
        Some((_, Data::Class(_) | Data::Method(_))) => Role::Field,
        Some((lambda, Data::Lambda { .. })) => {
            if file.ast[lambda].start == file.ast[id].start {
                Role::BareLambda
            } else {
                Role::Lambda
            }
        }
        Some((_, Data::Catch { .. })) => Role::Catch,
        Some((_, Data::Try { .. })) => Role::Resource,
        Some((_, Data::BindingPattern { .. })) => Role::Pattern,
        _ => Role::Local,
    }
}

pub(in super::super) fn names(file: &File<'_>, found: &mut Vec<Finding>) {
    let mut names = Names { file, found };
    for (id, node) in file.nodes() {
        match &node.data {
            Data::Class(class) => {
                names.class(class);
                for member in &class.members {
                    match file.data(*member) {
                        Data::Variable(field) => names.field(field, class.kind),
                        Data::Method(method) => names.method(method, class.kind),
                        _ => {}
                    }
                }
            }
            Data::Variable(_) => match role(file, id) {
                Role::Field => {}
                role => names.variable(id, role),
            },
            _ => {}
        }
    }
}
