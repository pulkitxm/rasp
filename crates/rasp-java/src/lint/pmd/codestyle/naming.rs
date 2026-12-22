use crate::ast::{ClassKind, Data, Flags, Id, Variable};
use crate::lint::pmd::overriding::Overriding;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::testing::Frameworks;
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::utility::Utility;
use crate::lint::pmd::{File, Violation};
use crate::token::TokenKind;

const CLASS: Kind = ("ClassNamingConventions", 1);
const DOLLAR: Kind = ("AvoidDollarSigns", 3);
const LOCAL: Kind = ("LocalVariableNamingConventions", 1);
const METHOD: Kind = ("MethodNamingConventions", 1);
const PACKAGE: Kind = ("PackageCase", 3);
const PARAMETER: Kind = ("FormalParameterNamingConventions", 1);
const TYPE_PARAMETER: Kind = ("TypeParameterNamingConventions", 4);

const CAMEL: &str = "[a-z][a-zA-Z0-9]*";
const PASCAL: &str = "[A-Z][a-zA-Z0-9]*";
const JUNIT3: &str = "test[A-Z0-9][a-zA-Z0-9]*";
const TEST_CLASS: &str = "^(Test|IT).*$|^[A-Z][a-zA-Z0-9]*(Test|Tests|TestCase|IT|ITCase)$";
const UPPER_LETTER: &str = "[A-Z]";
const TEST_SUFFIXES: [&str; 5] = ["Test", "Tests", "TestCase", "IT", "ITCase"];

fn matches(pattern: &str, name: &str) -> bool {
    let is_word = |rest: &str| rest.bytes().all(|byte| byte.is_ascii_alphanumeric());
    let starts = |is: fn(&u8) -> bool| name.as_bytes().first().is_some_and(is);
    match pattern {
        CAMEL => starts(u8::is_ascii_lowercase) && is_word(name),
        PASCAL => starts(u8::is_ascii_uppercase) && is_word(name),
        UPPER_LETTER => name.len() == 1 && starts(u8::is_ascii_uppercase),
        JUNIT3 => name.strip_prefix("test").is_some_and(|rest| {
            is_word(rest)
                && rest
                    .starts_with(|first: char| first.is_ascii_uppercase() || first.is_ascii_digit())
        }),
        _ => {
            name.starts_with("Test")
                || name.starts_with("IT")
                || starts(u8::is_ascii_uppercase)
                    && is_word(name)
                    && TEST_SUFFIXES
                        .iter()
                        .any(|suffix| name.len() > suffix.len() && name.ends_with(suffix))
        }
    }
}

fn check(
    file: &File<'_>,
    found: &mut Vec<Violation>,
    rule: Kind,
    span: Span,
    (kind, name, pattern): (&str, &str, &str),
) {
    if !matches(pattern, name) {
        let message = format!("The {kind} name '{name}' doesn't match '{pattern}'");
        report(file, found, rule, span, message);
    }
}

pub fn classes(file: &File<'_>, found: &mut Vec<Violation>) {
    let utility = Utility::new(file);
    let frameworks = Frameworks::new(file);
    for (id, class) in tree::classes(file) {
        if class.name.is_empty() {
            continue;
        }
        let mut pattern = PASCAL;
        let mut kind = match class.kind {
            ClassKind::Interface => "interface",
            ClassKind::Annotation => "annotation",
            ClassKind::Enum => "enum",
            ClassKind::Record => "record",
            _ => "class",
        };
        if !matches(PASCAL, class.name) || !matches(TEST_CLASS, class.name) {
            if utility.is_utility(file, id, class) {
                kind = "utility class";
            }
            if frameworks.is_test_class(file, id, class) {
                pattern = TEST_CLASS;
            }
        }
        let span = tree::name_span(file, id);
        check(file, found, CLASS, span, (kind, class.name, pattern));
    }
}

pub fn methods(file: &File<'_>, found: &mut Vec<Violation>) {
    let overriding = Overriding::new(file);
    let frameworks = Frameworks::new(file);
    for (id, method) in tree::methods(file) {
        if method.constructor || overriding.is_override(file, id) {
            continue;
        }
        let flags = tree::flags(file, method.modifiers);
        let (kind, pattern) = if flags.contains(Flags::NATIVE) {
            ("native method", CAMEL)
        } else if flags.contains(Flags::STATIC) {
            ("static method", CAMEL)
        } else if frameworks.is_jupiter_method(file, id) {
            ("JUnit Jupiter test method", CAMEL)
        } else if frameworks.is_junit4_method(file, id) {
            ("JUnit 4 test method", CAMEL)
        } else if frameworks.is_junit3_method(file, id, method) {
            ("JUnit 3 test method", JUNIT3)
        } else {
            ("instance method", CAMEL)
        };
        let span = tree::name_span(file, id);
        check(file, found, METHOD, span, (kind, method.name, pattern));
    }
}

pub fn type_parameters(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        if let Data::TypeParameter { name, .. } = node.data {
            let span = tree::span(file, id);
            let checked = ("type parameter", name, UPPER_LETTER);
            check(file, found, TYPE_PARAMETER, span, checked);
        }
    }
}

fn declared_span(file: &File<'_>, id: Id) -> Span {
    let (start, mut end) = tree::name_span(file, id);
    for token in file.tokens(end, file.ast[id].end) {
        match token.kind {
            TokenKind::LeftBracket => {}
            TokenKind::RightBracket => end = token.end,
            _ => break,
        }
    }
    (start, end)
}

fn is_final(file: &File<'_>, variable: &Variable<'_>) -> bool {
    tree::flags(file, variable.modifiers).contains(Flags::FINAL)
}

pub fn variables(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, variable) in tree::variables(file) {
        let name = variable.name;
        if matches(CAMEL, name) || name == "_" || variable.receiver_name.is_some() {
            continue;
        }
        let is_final = is_final(file, variable);
        let (rule, kind) = match tree::role(file, id) {
            Role::LambdaParameter if variable.ty.is_none() => (PARAMETER, "lambda parameter"),
            Role::LambdaParameter => (PARAMETER, "explicitly-typed lambda parameter"),
            Role::Parameter if is_final => (PARAMETER, "final method parameter"),
            Role::Parameter => (PARAMETER, "method parameter"),
            Role::CatchParameter => (LOCAL, "exception block parameter"),
            Role::Local | Role::ForInit if is_final => (LOCAL, "final local variable"),
            Role::Local | Role::ForInit => (LOCAL, "local variable"),
            _ => continue,
        };
        let span = declared_span(file, id);
        check(file, found, rule, span, (kind, name, CAMEL));
    }
}

pub fn dollar_signs(file: &File<'_>, found: &mut Vec<Violation>) {
    if !file.source.contains('$') {
        return;
    }
    for (id, node) in file.nodes() {
        let span = match &node.data {
            Data::Class(class) if class.name.contains('$') => tree::name_span(file, id),
            Data::Method(method) if method.name.contains('$') && !method.constructor => {
                tree::name_span(file, id)
            }
            Data::Variable(variable) if variable.name.contains('$') => declared_span(file, id),
            _ => continue,
        };
        let message = "Avoid using dollar signs in variable/method/class/interface names";
        report(file, found, DOLLAR, span, message);
    }
}

pub fn package_case(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, node) in file.nodes().take(2) {
        if let Data::Package { name, .. } = node.data {
            let (start, end) = tree::span(file, name);
            if file.text(start, end).chars().any(char::is_uppercase) {
                let message = "Package name contains upper case characters";
                report(file, found, PACKAGE, (start, end), message);
            }
        }
    }
}
