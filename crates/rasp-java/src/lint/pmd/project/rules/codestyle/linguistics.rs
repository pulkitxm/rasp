use super::starts::declarator_span;
use super::{has_any, list};
use crate::ast::{Id, Method};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::testing::is_void;
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::Ty;
use crate::lint::pmd::{File, Violation};
use crate::text::span;

const RULE: Kind = ("LinguisticNaming", 3);
const BOOLEAN: &str = "is,has,can,have,will,should";

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
struct Naming {
    ignored: Vec<String>,
    boolean_methods: Vec<String>,
    boolean_variables: Vec<String>,
    transforms: Vec<String>,
    checks_booleans: bool,
    checks_getters: bool,
    checks_setters: bool,
    checks_prefixed: bool,
    checks_transforms: bool,
    checks_fields: bool,
    checks_variables: bool,
}

pub(super) fn names(options: &mut Options<'_>) -> Check {
    let naming = Naming {
        ignored: list(options, "ignoredAnnotations", "java.lang.Override"),
        boolean_methods: list(options, "booleanMethodPrefixes", BOOLEAN),
        boolean_variables: list(options, "booleanFieldPrefixes", BOOLEAN),
        transforms: list(options, "transformMethodNames", "to,as"),
        checks_booleans: options.flag("checkBooleanMethod", true),
        checks_getters: options.flag("checkGetters", true),
        checks_setters: options.flag("checkSetters", true),
        checks_prefixed: options.flag("checkPrefixedTransformMethods", true),
        checks_transforms: options.flag("checkTransformMethods", false),
        checks_fields: options.flag("checkFields", true),
        checks_variables: options.flag("checkVariables", true),
    };
    Box::new(move |file, found| {
        for (id, method) in tree::methods(file) {
            if !method.constructor && !has_any(file, id, &naming.ignored) {
                naming.check_method(file, id, method, found);
            }
        }
        for (id, _) in tree::variables(file) {
            naming.check_variable(file, id, found);
        }
    })
}

fn starts_with_word(name: &str, prefix: &str) -> bool {
    let rest = name.strip_prefix(prefix);
    rest.and_then(|rest| rest.chars().next())
        .is_some_and(char::is_uppercase)
}

fn has_word(name: &str, word: &str) -> bool {
    let mut letters = word.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    let word = first.unwrap_or_default() + letters.as_str();
    name.split_once(word.as_str())
        .is_some_and(|(_, rest)| rest.chars().next().is_none_or(char::is_uppercase))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Letters {
    Upper,
    Lower,
    Digit,
    Link,
    Sign,
    Other,
}

fn letters(c: char) -> Letters {
    match c {
        '_' => Letters::Link,
        '$' => Letters::Sign,
        _ if c.is_uppercase() => Letters::Upper,
        _ if c.is_lowercase() => Letters::Lower,
        _ if c.is_numeric() => Letters::Digit,
        _ => Letters::Other,
    }
}

fn first_word(name: &str) -> &str {
    let mut before: Option<(Letters, usize)> = None;
    for (at, c) in name.char_indices() {
        let now = letters(c);
        if let Some((then, last)) = before.filter(|(then, _)| *then != now) {
            let is_capitalized = then == Letters::Upper && now == Letters::Lower;
            if !is_capitalized {
                return span(name, 0, at);
            }
            if last > 0 {
                return span(name, 0, last);
            }
        }
        before = Some((now, at));
    }
    name
}

fn is_boolean(file: &File<'_>, ty: Id) -> bool {
    let types = file.types();
    types.type_of(ty).unboxed() == Ty::BOOLEAN
        || types.is_a(ty, "java.util.concurrent.atomic.AtomicBoolean")
        || types.is_a(ty, "java.util.function.Predicate")
}

fn printed(file: &File<'_>, ty: Id) -> String {
    let mut text = String::new();
    tree::print_type(file, ty, &mut text);
    text
}

impl Naming {
    fn check_method(
        &self,
        file: &File<'_>,
        id: Id,
        method: &Method<'_>,
        found: &mut Vec<Violation>,
    ) {
        let name = method.name;
        let span = tree::name_span(file, id);
        let Some(ty) = method.return_type else {
            return;
        };
        let ty = tree::written_type(file, ty, span.0);
        let mut add = |text: String| {
            let message = format!("Linguistics Antipattern - The {text}");
            report(file, found, RULE, span, message);
        };
        let is_void = is_void(file, method);
        if self.checks_booleans && !is_void {
            for prefix in &self.boolean_methods {
                if starts_with_word(name, prefix) && !is_boolean(file, ty) {
                    add(format!(
                        "method '{name}' indicates linguistically it returns a boolean, but it returns '{}'",
                        printed(file, ty)
                    ));
                }
            }
        }
        if self.checks_setters
            && !is_void
            && starts_with_word(name, "set")
            && !is_own_type(file, id, ty)
        {
            add(format!(
                "setter '{name}' should not return any type except void linguistically"
            ));
        }
        if self.checks_getters && is_void && starts_with_word(name, "get") {
            add(format!(
                "getter '{name}' should not return void linguistically"
            ));
        }
        let transform =
            || format!("transform method '{name}' should not return void linguistically");
        if self.checks_prefixed
            && is_void
            && self.transforms.contains(&first_word(name).to_lowercase())
        {
            add(transform());
        }
        if self.checks_transforms
            && is_void
            && self.transforms.iter().any(|word| has_word(name, word))
        {
            add(transform());
        }
    }

    fn check_variable(&self, file: &File<'_>, id: Id, found: &mut Vec<Violation>) {
        let shown = match tree::role(file, id) {
            Role::Field if self.checks_fields => "field",
            Role::Local | Role::ForInit | Role::ForEach | Role::Resource
                if self.checks_variables =>
            {
                "variable"
            }
            _ => return,
        };
        let Some((name, ty)) =
            tree::variable(file, id).and_then(|variable| Some((variable.name, variable.ty?)))
        else {
            return;
        };
        for prefix in &self.boolean_variables {
            if !starts_with_word(name, prefix) {
                continue;
            }
            let ty = tree::written_type(file, ty, tree::name_span(file, id).0);
            if !is_boolean(file, ty) {
                let message = format!(
                    "Linguistics Antipattern - The {shown} '{name}' indicates linguistically it is a boolean, but it is '{}'",
                    printed(file, ty)
                );
                report(file, found, RULE, declarator_span(file, id), message);
            }
        }
    }
}

fn is_own_type(file: &File<'_>, id: Id, ty: Id) -> bool {
    let types = file.types();
    let class = tree::enclosing_class(file, id).and_then(|class| types.declared_class(class));
    class.is_some_and(|class| types.is_same(types.type_of(ty), types.declared_type(class)))
}
