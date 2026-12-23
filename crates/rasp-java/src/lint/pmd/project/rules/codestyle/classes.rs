use super::{has_any, list};
use crate::ast::{Class, ClassKind, Data, Flags, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, report};
use crate::lint::pmd::tree::{self, Role, Visibility};

const CONSTRUCTOR: Kind = ("AtLeastOneConstructor", 3);
const LATE_FIELD: Kind = ("FieldDeclarationsShouldBeAtStartOfClass", 3);
const PROTECTED_FIELD: Kind = ("AvoidProtectedFieldInFinalClass", 3);
const PROTECTED_METHOD: Kind = ("AvoidProtectedMethodInFinalClassNotExtending", 3);
const SUPER: Kind = ("CallSuperInConstructor", 3);

const GENERATORS: &str = "lombok.Data,lombok.Value,lombok.Builder,lombok.NoArgsConstructor,\
lombok.RequiredArgsConstructor,lombok.AllArgsConstructor";

pub(super) const fn is_class_or_interface(class: &Class<'_>) -> bool {
    matches!(class.kind, ClassKind::Class | ClassKind::Interface) && !class.name.is_empty()
}

fn is_constructor(file: &File<'_>, member: Id) -> bool {
    tree::method(file, member).is_some_and(|method| method.constructor)
}

pub(super) fn without_constructor(options: &mut Options<'_>) -> Check {
    let ignored = list(options, "ignoredAnnotations", GENERATORS);
    Box::new(move |file, found| {
        for (id, class) in tree::classes(file) {
            if !tree::is_regular_class(class)
                || tree::effective(file, id).contains(Flags::STATIC)
                || class.members.iter().any(|one| is_constructor(file, *one))
                || has_any(file, id, &ignored)
            {
                continue;
            }
            let is_member =
                |member: &&Id| matches!(file.data(**member), Data::Method(_) | Data::Variable(_));
            let mut members = class.members.iter().filter(is_member).peekable();
            let is_empty = members.peek().is_none();
            let is_static = |member: &Id| tree::effective(file, *member).contains(Flags::STATIC);
            if is_empty || !members.all(is_static) {
                let message = "Each class should declare at least one constructor";
                report(file, found, CONSTRUCTOR, tree::name_span(file, id), message);
            }
        }
    })
}

fn final_classes<'f, 's>(file: &'f File<'s>) -> impl Iterator<Item = &'f Class<'s>> {
    tree::classes(file)
        .filter(|(id, class)| {
            is_class_or_interface(class) && tree::effective(file, *id).contains(Flags::FINAL)
        })
        .map(|(_, class)| class)
}

pub(super) fn protected_fields(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for class in final_classes(file) {
            for run in tree::runs(file, &class.members) {
                let first = run.iter().copied().next().filter(|first| {
                    tree::variable(file, *first).is_some()
                        && tree::visibility(file, *first) == Visibility::Protected
                });
                if let Some(first) = first {
                    let message = "Avoid protected fields in a final class.  Change to private or package access.";
                    report(
                        file,
                        found,
                        PROTECTED_FIELD,
                        tree::name_span(file, first),
                        message,
                    );
                }
            }
        }
    })
}

pub(super) fn protected_methods(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for class in final_classes(file).filter(|class| class.extends.is_none()) {
            for &member in &class.members {
                let is_wrong = tree::method(file, member).is_some_and(|method| {
                    !method.constructor
                        && method.name != "finalize"
                        && tree::visibility(file, member) == Visibility::Protected
                });
                if is_wrong {
                    let message = "Avoid protected methods in a final class that doesnt extend anything other than Object.  Change to private or package access.";
                    report(
                        file,
                        found,
                        PROTECTED_METHOD,
                        tree::name_span(file, member),
                        message,
                    );
                }
            }
        }
    })
}

pub(super) fn missing_super(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        let extending = tree::classes(file)
            .filter(|(_, class)| tree::is_regular_class(class) && class.extends.is_some());
        for (_, class) in extending {
            for &member in &class.members {
                let Some(method) = tree::method(file, member).filter(|method| method.constructor)
                else {
                    continue;
                };
                let statements = method.body.and_then(|body| tree::block(file, body));
                if !statements
                    .unwrap_or_default()
                    .iter()
                    .any(|one| is_chained(file, *one))
                {
                    let message = "It is a good practice to call super() in a constructor";
                    report(file, found, SUPER, tree::name_span(file, member), message);
                }
            }
        }
    })
}

pub(super) fn is_chained(file: &File<'_>, statement: Id) -> bool {
    let Data::ExpressionStatement { expr } = file.data(statement) else {
        return false;
    };
    let Data::MethodInvocation { select, .. } = file.data(*expr) else {
        return false;
    };
    matches!(
        file.data(*select),
        Data::Identifier {
            name: "this" | "super"
        } | Data::MemberSelect {
            name: "this" | "super",
            ..
        }
    )
}

#[derive(Clone, Copy)]
struct Late {
    anonymous: bool,
    enums: bool,
    interfaces: bool,
}

pub(super) fn late_fields(options: &mut Options<'_>) -> Check {
    let ignored = Late {
        anonymous: options.flag("ignoreAnonymousClassDeclarations", true),
        enums: options.flag("ignoreEnumDeclarations", true),
        interfaces: options.flag("ignoreInterfaceDeclarations", false),
    };
    Box::new(move |file, found| {
        for (_, class) in tree::classes(file) {
            let mut is_late = false;
            for run in tree::runs(file, &class.members) {
                let Some((&first, rest)) = run.split_first() else {
                    continue;
                };
                if tree::variable(file, first).is_none() {
                    is_late |= ends_fields(file, first, ignored);
                } else if is_late
                    && tree::role(file, first) == Role::Field
                    && !(ignored.anonymous && rest.is_empty() && is_anonymous(file, first))
                {
                    let message = "Fields should be declared at the top of the class, before any method declarations, constructors, initializers or inner classes.";
                    report(
                        file,
                        found,
                        LATE_FIELD,
                        tree::name_span(file, first),
                        message,
                    );
                }
            }
        }
    })
}

fn ends_fields(file: &File<'_>, member: Id, ignored: Late) -> bool {
    match file.data(member) {
        Data::Class(class) => match class.kind {
            ClassKind::Enum => !ignored.enums,
            ClassKind::Interface => !ignored.interfaces,
            _ => true,
        },
        Data::Method(_) => true,
        _ => false,
    }
}

fn is_anonymous(file: &File<'_>, field: Id) -> bool {
    let init = tree::variable(file, field).and_then(|field| field.init);
    init.is_some_and(|init| {
        matches!(
            tree::stripped(file, init),
            Data::NewClass { body: Some(_), .. }
        )
    })
}
