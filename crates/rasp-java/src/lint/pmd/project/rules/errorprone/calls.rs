use super::shared::{dotted, is_negative, is_statement_call, receiver};
use crate::ast::{Class, Data, Id, Method, UnaryOp};
use crate::lint::pmd::expressions::{boolean, constructor_call};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::types::Ty;
use crate::lint::pmd::utility::is_main;
use crate::lint::pmd::{File, Violation, errorprone};

const ASSERTION: Kind = ("UnnecessaryBooleanAssertion", 3);
const BUFFER: Kind = ("StringBufferInstantiationWithChar", 4);
const CASE: Kind = ("UnnecessaryCaseChange", 3);
const DATE_FORMAT: Kind = ("SimpleDateFormatNeedsLocale", 3);
const IMMUTABLE: Kind = ("UselessOperationOnImmutable", 3);
const INTERNAL: Kind = ("UnsupportedJdkApiUsage", 3);
const LOADER: Kind = ("UseProperClassLoader", 3);
const ORDER: Kind = ("AssertEqualsArgumentOrder", 3);
const PURE: Kind = ("UselessPureMethodCall", 3);
const SKIP: Kind = ("CheckSkipResult", 3);
const SUN: Kind = ("DontImportSun", 4);
const TERMINATE: Kind = ("DoNotTerminateVM", 3);

const ASSERTIONS: [&str; 5] = [
    "junit.framework.TestCase",
    "org.junit.Assert",
    "org.junit.jupiter.api.Assertions",
    "org.testng.Assert",
    "org.springframework.test.util.AssertionErrors",
];

const EQUALS: [(&str, usize, usize); 15] = [
    ("org.junit.jupiter.api.Assertions#assertEquals(_*)", 1, 0),
    ("org.junit.Assert#assertEquals(_,_)", 1, 0),
    ("org.junit.Assert#assertEquals(java.lang.String,_,_)", 2, 1),
    ("junit.framework.TestCase#assertEquals(_,_)", 1, 0),
    (
        "junit.framework.TestCase#assertEquals(java.lang.String,_,_)",
        2,
        1,
    ),
    (
        "org.springframework.test.util.AssertionErrors#assertEquals(_,_,_)",
        2,
        1,
    ),
    ("org.junit.Assert#assertEquals(double,double,double)", 1, 0),
    ("org.junit.Assert#assertEquals(float,float,float)", 1, 0),
    (
        "org.junit.Assert#assertEquals(java.lang.String,_,_,_)",
        2,
        1,
    ),
    (
        "junit.framework.TestCase#assertEquals(double,double,double)",
        1,
        0,
    ),
    (
        "junit.framework.TestCase#assertEquals(float,float,float)",
        1,
        0,
    ),
    (
        "junit.framework.TestCase#assertEquals(java.lang.String,_,_,_)",
        2,
        1,
    ),
    ("org.testng.Assert#assertEquals(_*)", 0, 1),
    (
        "org.skyscreamer.jsonassert.JSONAssert#assertEquals(_,_,_)",
        1,
        0,
    ),
    (
        "org.skyscreamer.jsonassert.JSONAssert#assertEquals(_,_,_,_)",
        2,
        1,
    ),
];

const VALUES: [&str; 5] = [
    "java.math.BigDecimal",
    "java.math.BigInteger",
    "java.time.temporal.Temporal",
    "java.time.Duration",
    "java.time.Period",
];

type Called<'f, 's> = (Id, Option<Id>, &'s str, &'f [Id]);

fn calls<'f, 's>(file: &'f File<'s>) -> impl Iterator<Item = Called<'f, 's>> {
    file.nodes().filter_map(|(id, _)| {
        let (target, name, args) = tree::called(file, id)?;
        Some((id, target, name, args))
    })
}

fn add(file: &File<'_>, found: &mut Vec<Violation>, kind: Kind, id: Id, message: &str) {
    report(file, found, kind, tree::location(file, id), message);
}

pub(super) fn class_loaders(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _, name, _) in calls(file) {
        if name == "getClassLoader" && file.types().matches(id, "java.lang.Class#getClassLoader()")
        {
            let message = "In J2EE, getClassLoader() might not work as expected.  Use Thread.currentThread().getContextClassLoader() instead.";
            add(file, found, LOADER, id, message);
        }
    }
}

pub(super) fn terminations(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _, name, _) in calls(file) {
        let patterns: &[&str] = match name {
            "exit" => &["java.lang.System#exit(int)", "java.lang.Runtime#exit(int)"],
            "halt" => &["java.lang.Runtime#halt(int)"],
            _ => continue,
        };
        if patterns
            .iter()
            .any(|pattern| file.types().matches(id, pattern))
            && is_outside_main(file, id)
        {
            let message = "System.exit() should not be used in J2EE/JEE apps";
            add(file, found, TERMINATE, id, message);
        }
    }
}

fn is_outside_main(file: &File<'_>, call: Id) -> bool {
    file.ancestors(call).any(|above| {
        let owner = file
            .parent(above)
            .and_then(|owner| tree::class(file, owner));
        match (file.data(above), owner) {
            (Data::Method(method), Some(owner)) => {
                !method.constructor && !is_main_method(file, owner, above, method)
            }
            (Data::Block { .. }, Some(_)) => true,
            _ => false,
        }
    })
}

fn is_main_method(file: &File<'_>, owner: &Class<'_>, id: Id, method: &Method<'_>) -> bool {
    method.name == "main" && is_main(file, owner, id, method)
}

pub(super) fn internal_api(file: &File<'_>, found: &mut Vec<Violation>) {
    let message = "Do not use unsupported JDK API";
    for id in imports(file, &["sun.", "jdk.internal."]) {
        report(file, found, INTERNAL, tree::span(file, id), message);
    }
    for (id, ..) in calls(file) {
        let is_unsafe = ["sun.misc.Unsafe#_(_*)", "jdk.internal.misc.Unsafe#_(_*)"]
            .iter()
            .any(|pattern| file.types().matches(id, pattern));
        if is_unsafe {
            add(file, found, INTERNAL, id, message);
        }
    }
}

pub(super) fn sun_imports(file: &File<'_>, found: &mut Vec<Violation>) {
    for id in imports(file, &["sun."]) {
        let message = "Avoid importing anything from the sun.* packages";
        report(file, found, SUN, tree::span(file, id), message);
    }
}

fn imports(file: &File<'_>, prefixes: &[&str]) -> Vec<Id> {
    let Data::CompilationUnit { imports, .. } = file.data(file.root) else {
        return Vec::new();
    };
    let is_wanted = |id: &Id| {
        let Data::Import { name, .. } = file.data(*id) else {
            return false;
        };
        let name = dotted(file, *name);
        let name = name.strip_suffix(".*").unwrap_or(&name);
        prefixes.iter().any(|prefix| name.starts_with(prefix))
    };
    imports.iter().copied().filter(is_wanted).collect()
}

pub(super) fn date_formats(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _) in file.nodes() {
        let is_wanted = matches!(constructor_call(file, id), Some((_, [_])))
            && file.types().is_a(id, "java.text.SimpleDateFormat");
        if is_wanted {
            let message = "When instantiating a SimpleDateFormat object, specify a Locale";
            add(file, found, DATE_FORMAT, id, message);
        }
    }
}

pub(super) fn buffers_with_char(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _) in file.nodes() {
        let Some((_, args)) = constructor_call(file, id) else {
            continue;
        };
        let is_char = |arg: &Id| types.type_of(tree::strip(file, *arg)) == Ty::CHAR;
        let is_buffer = args.iter().any(is_char)
            && ["StringBuilder", "StringBuffer"]
                .iter()
                .any(|name| types.matches(id, &format!("java.lang.{name}#new(int)")));
        if is_buffer {
            let message = "Argument to `new StringBuilder()` or `new StringBuffer()` is implicitly converted from char to int";
            add(file, found, BUFFER, id, message);
        }
    }
}

pub(super) fn boolean_assertions(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _, name, args) in calls(file) {
        if matches!(name, "assertTrue" | "assertFalse")
            && args.iter().any(|arg| is_fixed(file, *arg))
            && ASSERTIONS
                .iter()
                .any(|owner| file.types().matches(id, &format!("{owner}#{name}(_*)")))
        {
            let message = "assertTrue(true) or similar statements are unnecessary";
            add(file, found, ASSERTION, id, message);
        }
    }
}

fn is_fixed(file: &File<'_>, expression: Id) -> bool {
    let is_literal = |id: Id| boolean(file, id).is_some();
    is_literal(expression)
        || matches!(tree::stripped(file, expression), Data::Unary { op: UnaryOp::Not, expr }
            if is_literal(*expr))
}

pub(super) fn case_changes(file: &File<'_>, found: &mut Vec<Violation>) {
    let changes_case = |id: Id| {
        matches!(
            tree::called(file, tree::strip(file, id)),
            Some((_, "toLowerCase" | "toUpperCase", []))
        )
    };
    for (id, target, name, args) in calls(file) {
        if let ("equals" | "equalsIgnoreCase", [arg]) = (name, args)
            && (target.is_some_and(changes_case) || changes_case(*arg))
        {
            let message = "Using equalsIgnoreCase() is cleaner than using toUpperCase/toLowerCase().equals().";
            add(file, found, CASE, id, message);
        }
    }
}

pub(super) fn assertion_order(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    let is_known = |id: Id| types.constant(id).is_some();
    let is_literal =
        |id: Id| matches!(tree::stripped(file, id), Data::Literal { .. }) && !is_negative(file, id);
    for (id, _, name, args) in calls(file) {
        if name != "assertEquals" {
            continue;
        }
        let is_mixed = EQUALS.iter().any(|(pattern, actual, expected)| {
            let (Some(actual), Some(expected)) = (args.get(*actual), args.get(*expected)) else {
                return false;
            };
            types.matches(id, pattern)
                && is_known(*actual)
                && (!is_known(*expected) || !is_literal(*expected) && is_literal(*actual))
        });
        if is_mixed {
            let message = "This assertEquals() call has mixed up expected and actual arguments";
            add(file, found, ORDER, id, message);
        }
    }
}

pub(super) fn skipped(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, _, name, _) in calls(file) {
        if name == "skip"
            && is_statement_call(file, id)
            && file.types().matches(id, "java.io.InputStream#skip(long)")
        {
            let message = "Check the value returned by the skip() method of an InputStream to see if the requested number of bytes has been skipped.";
            add(file, found, SKIP, id, message);
        }
    }
}

pub(super) fn pure_statements(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, node) in file.nodes() {
        let Data::ExpressionStatement { expr } = node.data else {
            continue;
        };
        let call = tree::strip(file, expr);
        let Some((_, name, args)) = tree::called(file, call) else {
            continue;
        };
        let sig = types.call(call).sig;
        if tree::is_whole(file, id) && errorprone::is_pure(file, call, name, args, &sig) {
            let message = format!("Do not call pure method {name} if the result is not used.");
            report(file, found, PURE, tree::span(file, id), message);
        }
    }
}

pub(super) fn on_immutable(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _, name, _) in calls(file) {
        let Some(target) = receiver(file, id).filter(|_| is_statement_call(file, id)) else {
            continue;
        };
        let is_ignored = if types.is_a(target, "java.lang.String") {
            name != "getChars"
        } else {
            VALUES.iter().any(|value| types.is_a(target, value))
        };
        if is_ignored && types.type_of(id) != Ty::VOID {
            let message = "The result of an operation on an immutable object is ignored";
            add(file, found, IMMUTABLE, id, message);
        }
    }
}
