use crate::ast::{ClassKind, Data, Flags, Variable};
use crate::lint::checkstyle::project::{Options, Pattern};
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::typing::{declared_nodes, is_lombok_val};
use crate::lint::pmd::utility::is_utility;
use crate::lint::pmd::{File, Violation, testing};

const CLASS: Kind = ("ClassNamingConventions", 1);
const DOLLAR: Kind = ("AvoidDollarSigns", 3);
const LOCAL: Kind = ("LocalVariableNamingConventions", 1);
const METHOD: Kind = ("MethodNamingConventions", 1);
const PACKAGE: Kind = ("PackageCase", 3);
const PARAMETER: Kind = ("FormalParameterNamingConventions", 1);
const TYPE_PARAMETER: Kind = ("TypeParameterNamingConventions", 4);

pub(crate) const CAMEL: &str = "[a-z][a-zA-Z0-9]*";
const PASCAL: &str = "[A-Z][a-zA-Z0-9]*";
pub(crate) const CONSTANT: &str = "[A-Z][A-Z_0-9]*";
const JUNIT3: &str = "test[A-Z0-9][a-zA-Z0-9]*";
const TEST_CLASS: &str = "^(Test|IT).*$|^[A-Z][a-zA-Z0-9]*(Test|Tests|TestCase|IT|ITCase)$";
const UPPER_LETTER: &str = "[A-Z]";
const TEST_SUFFIXES: [&str; 5] = ["Test", "Tests", "TestCase", "IT", "ITCase"];

const KNOWN_CAMEL: Convention = Convention::Known(CAMEL);
const KNOWN_PASCAL: Convention = Convention::Known(PASCAL);

pub(crate) enum Convention {
    Known(&'static str),
    Own(String, Pattern),
}

impl Convention {
    pub(crate) fn read(
        options: &mut Options<'_>,
        name: &'static str,
        default: &'static str,
    ) -> Self {
        match options.given(name) {
            None => Self::Known(default),
            Some(text) => Self::Own(text.to_owned(), options.compile(name, text)),
        }
    }

    fn text(&self) -> &str {
        match self {
            Self::Known(text) => text,
            Self::Own(text, _) => text,
        }
    }

    fn matches(&self, name: &str) -> bool {
        match self {
            Self::Known(text) => matches(text, name),
            Self::Own(_, pattern) => pattern.is_match(name),
        }
    }
}

fn matches(pattern: &str, name: &str) -> bool {
    let is_word = |rest: &str| rest.bytes().all(|byte| byte.is_ascii_alphanumeric());
    let starts = |is: fn(&u8) -> bool| name.as_bytes().first().is_some_and(is);
    match pattern {
        CAMEL => starts(u8::is_ascii_lowercase) && is_word(name),
        PASCAL => starts(u8::is_ascii_uppercase) && is_word(name),
        UPPER_LETTER => name.len() == 1 && starts(u8::is_ascii_uppercase),
        CONSTANT => {
            let is_upper =
                |byte: u8| byte.is_ascii_uppercase() || byte == b'_' || byte.is_ascii_digit();
            starts(u8::is_ascii_uppercase) && name.bytes().all(is_upper)
        }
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

pub(crate) fn check_name(
    file: &File<'_>,
    found: &mut Vec<Violation>,
    rule: Kind,
    span: Span,
    (kind, name, convention): (&str, &str, &Convention),
) {
    if !convention.matches(name) {
        let pattern = convention.text();
        let message = format!("The {kind} name '{name}' doesn't match '{pattern}'");
        report(file, found, rule, span, message);
    }
}

struct ClassNames {
    concrete: Convention,
    abstracts: Convention,
    interfaces: Convention,
    enums: Convention,
    annotations: Convention,
    utilities: Convention,
    tests: Convention,
}

const CLASS_NAMES: ClassNames = ClassNames {
    concrete: KNOWN_PASCAL,
    abstracts: KNOWN_PASCAL,
    interfaces: KNOWN_PASCAL,
    enums: KNOWN_PASCAL,
    annotations: KNOWN_PASCAL,
    utilities: KNOWN_PASCAL,
    tests: Convention::Known(TEST_CLASS),
};

impl ClassNames {
    const fn all(&self) -> [&Convention; 7] {
        [
            &self.concrete,
            &self.abstracts,
            &self.interfaces,
            &self.enums,
            &self.annotations,
            &self.utilities,
            &self.tests,
        ]
    }
}

pub(super) fn classes(file: &File<'_>, found: &mut Vec<Violation>) {
    named_classes(file, &CLASS_NAMES, found);
}

pub(crate) fn class_names(options: &mut Options<'_>) -> Check {
    let names = ClassNames {
        concrete: Convention::read(options, "classPattern", PASCAL),
        abstracts: Convention::read(options, "abstractClassPattern", PASCAL),
        interfaces: Convention::read(options, "interfacePattern", PASCAL),
        enums: Convention::read(options, "enumPattern", PASCAL),
        annotations: Convention::read(options, "annotationPattern", PASCAL),
        utilities: Convention::read(options, "utilityClassPattern", PASCAL),
        tests: Convention::read(options, "testClassPattern", TEST_CLASS),
    };
    Box::new(move |file, found| named_classes(file, &names, found))
}

fn named_classes(file: &File<'_>, names: &ClassNames, found: &mut Vec<Violation>) {
    let mut nodes = None;
    for (id, class) in tree::classes(file) {
        if class.name.is_empty() || names.all().iter().all(|one| one.matches(class.name)) {
            continue;
        }
        let is_utility = is_utility(file, id, class);
        let kind = match class.kind {
            _ if is_utility => "utility class",
            ClassKind::Interface => "interface",
            ClassKind::Annotation => "annotation",
            ClassKind::Enum => "enum",
            ClassKind::Record => "record",
            _ => "class",
        };
        let is_test = !tree::is_nested(file, id) && {
            let nodes = nodes.get_or_insert_with(|| declared_nodes(file));
            testing::is_test_class(file, nodes, id, class)
        };
        let convention = match class.kind {
            _ if is_test => &names.tests,
            _ if is_utility => &names.utilities,
            ClassKind::Interface => &names.interfaces,
            ClassKind::Annotation => &names.annotations,
            ClassKind::Enum => &names.enums,
            ClassKind::Class if tree::explicit(file, id, Flags::ABSTRACT) => &names.abstracts,
            _ => &names.concrete,
        };
        let span = tree::name_span(file, id);
        check_name(file, found, CLASS, span, (kind, class.name, convention));
    }
}

struct MethodNames {
    instances: Convention,
    statics: Convention,
    natives: Convention,
    junit3: Convention,
    junit4: Convention,
    jupiter: (&'static str, Convention),
}

const JUPITER: &str = "JUnit Jupiter test method";
const METHOD_NAMES: MethodNames = MethodNames {
    instances: KNOWN_CAMEL,
    statics: KNOWN_CAMEL,
    natives: KNOWN_CAMEL,
    junit3: Convention::Known(JUNIT3),
    junit4: KNOWN_CAMEL,
    jupiter: (JUPITER, KNOWN_CAMEL),
};

pub(super) fn methods(file: &File<'_>, found: &mut Vec<Violation>) {
    named_methods(file, &METHOD_NAMES, found);
}

pub(crate) fn method_names(options: &mut Options<'_>) -> Check {
    let old = Convention::read(options, "junit5TestPattern", CAMEL);
    let new = Convention::read(options, "junitJupiterTestPattern", CAMEL);
    let is_old = matches!(old, Convention::Own(..)) && matches!(new, Convention::Known(_));
    let names = MethodNames {
        instances: Convention::read(options, "methodPattern", CAMEL),
        statics: Convention::read(options, "staticPattern", CAMEL),
        natives: Convention::read(options, "nativePattern", CAMEL),
        junit3: Convention::read(options, "junit3TestPattern", JUNIT3),
        junit4: Convention::read(options, "junit4TestPattern", CAMEL),
        jupiter: if is_old {
            ("JUnit 5 test method", old)
        } else {
            (JUPITER, new)
        },
    };
    Box::new(move |file, found| named_methods(file, &names, found))
}

fn named_methods(file: &File<'_>, names: &MethodNames, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, method) in tree::methods(file) {
        if method.constructor || types.overridden(id).is_some() {
            continue;
        }
        let flags = tree::flags(file, method.modifiers);
        let (kind, convention) = if flags.contains(Flags::NATIVE) {
            ("native method", &names.natives)
        } else if flags.contains(Flags::STATIC) {
            ("static method", &names.statics)
        } else if testing::is_jupiter_method(file, id) {
            (names.jupiter.0, &names.jupiter.1)
        } else if testing::is_junit4_method(file, id) {
            ("JUnit 4 test method", &names.junit4)
        } else if testing::is_junit3_method(file, id, method) {
            ("JUnit 3 test method", &names.junit3)
        } else {
            ("instance method", &names.instances)
        };
        let span = tree::name_span(file, id);
        check_name(file, found, METHOD, span, (kind, method.name, convention));
    }
}

pub(super) fn type_parameters(file: &File<'_>, found: &mut Vec<Violation>) {
    named_type_parameters(file, &Convention::Known(UPPER_LETTER), found);
}

pub(crate) fn type_parameter_names(options: &mut Options<'_>) -> Check {
    let convention = Convention::read(options, "typeParameterNamePattern", UPPER_LETTER);
    Box::new(move |file, found| named_type_parameters(file, &convention, found))
}

fn named_type_parameters(file: &File<'_>, convention: &Convention, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        if let Data::TypeParameter { name, .. } = node.data {
            let span = tree::span(file, id);
            let checked = ("type parameter", name, convention);
            check_name(file, found, TYPE_PARAMETER, span, checked);
        }
    }
}

fn is_final(file: &File<'_>, variable: &Variable<'_>) -> bool {
    tree::flags(file, variable.modifiers).contains(Flags::FINAL)
}

struct VariableNames {
    parameters: Convention,
    final_parameters: Convention,
    lambda_parameters: Convention,
    typed_lambda_parameters: Convention,
    locals: Convention,
    final_locals: Convention,
    exceptions: Convention,
    knows_lombok: bool,
}

const VARIABLE_NAMES: VariableNames = VariableNames {
    parameters: KNOWN_CAMEL,
    final_parameters: KNOWN_CAMEL,
    lambda_parameters: KNOWN_CAMEL,
    typed_lambda_parameters: KNOWN_CAMEL,
    locals: KNOWN_CAMEL,
    final_locals: KNOWN_CAMEL,
    exceptions: KNOWN_CAMEL,
    knows_lombok: false,
};

impl VariableNames {
    const fn all(&self) -> [&Convention; 7] {
        [
            &self.parameters,
            &self.final_parameters,
            &self.lambda_parameters,
            &self.typed_lambda_parameters,
            &self.locals,
            &self.final_locals,
            &self.exceptions,
        ]
    }
}

pub(super) fn variables(file: &File<'_>, found: &mut Vec<Violation>) {
    named_variables(file, &VARIABLE_NAMES, &[PARAMETER, LOCAL], found);
}

pub(crate) fn parameter_names(options: &mut Options<'_>) -> Check {
    let names = VariableNames {
        parameters: Convention::read(options, "methodParameterPattern", CAMEL),
        final_parameters: Convention::read(options, "finalMethodParameterPattern", CAMEL),
        lambda_parameters: Convention::read(options, "lambdaParameterPattern", CAMEL),
        typed_lambda_parameters: Convention::read(options, "explicitLambdaParameterPattern", CAMEL),
        knows_lombok: true,
        ..VARIABLE_NAMES
    };
    Box::new(move |file, found| named_variables(file, &names, &[PARAMETER], found))
}

pub(crate) fn local_names(options: &mut Options<'_>) -> Check {
    let names = VariableNames {
        locals: Convention::read(options, "localVarPattern", CAMEL),
        final_locals: Convention::read(options, "finalVarPattern", CAMEL),
        exceptions: Convention::read(options, "catchParameterPattern", CAMEL),
        knows_lombok: true,
        ..VARIABLE_NAMES
    };
    Box::new(move |file, found| named_variables(file, &names, &[LOCAL], found))
}

fn named_variables(
    file: &File<'_>,
    names: &VariableNames,
    rules: &[Kind],
    found: &mut Vec<Violation>,
) {
    for (id, variable) in tree::variables(file) {
        let name = variable.name;
        if name == "_"
            || variable.receiver_name.is_some()
            || names.all().iter().all(|one| one.matches(name))
        {
            continue;
        }
        let is_final =
            is_final(file, variable) || names.knows_lombok && is_lombok_val(file, variable);
        let (rule, kind, convention) = match tree::role(file, id) {
            Role::LambdaParameter if variable.ty.is_none() => {
                (PARAMETER, "lambda parameter", &names.lambda_parameters)
            }
            Role::LambdaParameter => (
                PARAMETER,
                "explicitly-typed lambda parameter",
                &names.typed_lambda_parameters,
            ),
            Role::Parameter if is_final => {
                (PARAMETER, "final method parameter", &names.final_parameters)
            }
            Role::Parameter => (PARAMETER, "method parameter", &names.parameters),
            Role::CatchParameter => (LOCAL, "exception block parameter", &names.exceptions),
            Role::Local | Role::ForInit if is_final => {
                (LOCAL, "final local variable", &names.final_locals)
            }
            Role::Local | Role::ForInit => (LOCAL, "local variable", &names.locals),
            _ => continue,
        };
        if rules.contains(&rule) {
            let span = tree::declared_span(file, id);
            check_name(file, found, rule, span, (kind, name, convention));
        }
    }
}

pub(super) fn dollar_signs(file: &File<'_>, found: &mut Vec<Violation>) {
    if !file.source.contains('$') {
        return;
    }
    for (id, node) in file.nodes() {
        let span = match &node.data {
            Data::Class(class) if class.name.contains('$') => tree::name_span(file, id),
            Data::Method(method) if method.name.contains('$') && !method.constructor => {
                tree::name_span(file, id)
            }
            Data::Variable(variable) if variable.name.contains('$') => {
                tree::declared_span(file, id)
            }
            _ => continue,
        };
        let message = "Avoid using dollar signs in variable/method/class/interface names";
        report(file, found, DOLLAR, span, message);
    }
}

pub(super) fn package_case(file: &File<'_>, found: &mut Vec<Violation>) {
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
