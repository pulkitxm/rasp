use crate::ast::{ClassKind, Data, Id};
use crate::lint::pmd::expressions::{boolean, constructor_call};
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree;
use crate::lint::pmd::{File, Violation};

const ACCESSIBILITY: Kind = ("AvoidAccessibilityAlteration", 3);
const DECIMAL: Kind = ("AvoidDecimalLiteralsInBigDecimalConstructor", 3);
const GARBAGE: Kind = ("DoNotCallGarbageCollectionExplicitly", 2);
const LOCALE: Kind = ("UseLocaleWithCaseConversions", 3);
const TEMPORARY: Kind = ("UnnecessaryConversionTemporary", 3);
const TO_ARRAY: Kind = ("ClassCastExceptionWithToArray", 3);

const NUMBERS: [&str; 6] = [
    "java.lang.Integer",
    "java.lang.Long",
    "java.lang.Float",
    "java.lang.Byte",
    "java.lang.Double",
    "java.lang.Short",
];
const PRIVILEGED: &str = "java.security.PrivilegedAction";

pub(super) fn invocations(file: &File<'_>, found: &mut Vec<Violation>) {
    let types = file.types();
    for (id, _) in file.nodes() {
        let mut add = |kind: Kind, message: &str| {
            report(file, found, kind, tree::location(file, id), message);
        };
        if let Some((_, [_])) = constructor_call(file, id) {
            if types.matches(id, "java.math.BigDecimal#new(double)") {
                add(
                    DECIMAL,
                    "Avoid creating BigDecimal with a decimal (float/double) literal. Use a String literal",
                );
            }
            continue;
        }
        let Some((target, name, args)) = tree::called(file, id) else {
            continue;
        };
        let inner = target.map(|target| tree::strip(file, target));
        match (name, args) {
            ("toLowerCase" | "toUpperCase", []) => {
                let of_hex = inner
                    .and_then(|inner| tree::called(file, inner))
                    .is_some_and(|(_, name, _)| name == "toHexString");
                if !of_hex && types.matches(id, &format!("java.lang.String#{name}()")) {
                    let message =
                        "When doing a String.toLowerCase()/toUpperCase() call, use a Locale";
                    add(LOCALE, message);
                }
            }
            ("gc" | "runFinalization", []) => {
                let is_collection = ["System", "Runtime"]
                    .iter()
                    .any(|owner| types.matches(id, &format!("java.lang.{owner}#{name}()")));
                if is_collection {
                    add(GARBAGE, "Do not explicitly trigger a garbage collection.");
                }
            }
            ("toString", _) => {
                let is_temporary = inner.is_some_and(|inner| {
                    constructor_call(file, inner).is_some()
                        && NUMBERS.iter().any(|name| types.is_a(inner, name))
                });
                if is_temporary {
                    let message =
                        "Avoid unnecessary temporaries when converting primitives to Strings";
                    add(TEMPORARY, message);
                }
            }
            ("setAccessible", _) if alters_accessibility(file, id, args) => {
                let message = "You should not modify visibility of constructors, methods or fields using setAccessible()";
                add(ACCESSIBILITY, message);
            }
            ("toArray", [])
                if is_cast_to_array(file, id)
                    && types.matches(id, "java.util.Collection#toArray()") =>
            {
                let message = "This usage of the Collection.toArray() method will throw a ClassCastException.";
                add(TO_ARRAY, message);
            }
            _ => {}
        }
    }
}

fn is_cast_to_array(file: &File<'_>, id: Id) -> bool {
    let Some(Data::TypeCast { ty, .. }) = tree::parent_data(file, id) else {
        return false;
    };
    let mut element = *ty;
    let mut is_array = false;
    loop {
        element = match file.data(element) {
            Data::AnnotatedType { ty, .. } => *ty,
            Data::ArrayType { element } => {
                is_array = true;
                *element
            }
            _ => break,
        };
    }
    is_array
        && !matches!(file.data(element), Data::PrimitiveType { .. })
        && !file
            .types()
            .is_exactly(file.types().type_of(element), "java.lang.Object")
}

fn alters_accessibility(file: &File<'_>, id: Id, args: &[Id]) -> bool {
    let types = file.types();
    if args.iter().any(|arg| boolean(file, *arg) == Some(false)) {
        return false;
    }
    let is_matched = types.matches(
        id,
        "java.lang.reflect.AccessibleObject#setAccessible(boolean)",
    ) || types.matches(
        id,
        "_#setAccessible(java.lang.reflect.AccessibleObject[],boolean)",
    );
    if !is_matched {
        return false;
    }
    let (mut in_creation, mut in_class) = (false, false);
    for above in file.ancestors(id) {
        let is_privileged = match file.data(above) {
            Data::NewClass { body, .. }
                if !in_creation && constructor_call(file, above).is_some() =>
            {
                in_creation = true;
                body.is_some() && types.is_a(above, PRIVILEGED)
            }
            Data::Class(class)
                if !in_class
                    && matches!(class.kind, ClassKind::Class | ClassKind::Interface)
                    && !tree::is_anonymous(class) =>
            {
                in_class = true;
                types.is_class_a(above, PRIVILEGED)
            }
            Data::Lambda { .. } => types.is_a(above, PRIVILEGED),
            _ => false,
        };
        if is_privileged {
            return false;
        }
    }
    true
}
