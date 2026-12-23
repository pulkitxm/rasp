use crate::ast::{Class, ClassKind, Data, Flags, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::tree::{self, Role, Visibility};
use crate::lint::pmd::typing::is_annotated;
use crate::lint::pmd::{File, Violation, comments};

const ANNOTATION: Kind = ("UnnecessaryAnnotationValueElement", 3);
const CONSTRUCTOR: Kind = ("UnnecessaryConstructor", 3);
const FINAL: Kind = ("FinalParameterInAbstractMethod", 1);
const MODIFIER: Kind = ("UnnecessaryModifier", 3);
const PACKAGE: Kind = ("NoPackage", 3);
const THIS: Kind = ("UselessQualifiedThis", 3);

const INJECTED: [&str; 3] = [
    "javax.inject.Inject",
    "com.google.inject.Inject",
    "org.springframework.beans.factory.annotation.Autowired",
];

pub(super) fn final_parameter_in_abstract_method(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, method) in tree::methods(file) {
        let has_final = || {
            let mut params = method.params.iter();
            params.any(|param| tree::explicit(file, *param, Flags::FINAL))
        };
        if !method.constructor && method.body.is_none() && has_final() {
            let message = "Final parameter in abstract method";
            report(file, found, FINAL, tree::name_span(file, id), message);
        }
    }
}

pub(super) fn no_package(file: &File<'_>, found: &mut Vec<Violation>) {
    let Data::CompilationUnit {
        package: None,
        types,
        ..
    } = file.data(file.root)
    else {
        return;
    };
    let first = types
        .iter()
        .find(|id| matches!(file.data(**id), Data::Class(_)));
    if let Some(first) = first {
        let message =
            "All classes, interfaces, enums and annotations must belong to a named package";
        report(file, found, PACKAGE, tree::name_span(file, *first), message);
    }
}

pub(super) fn unnecessary_annotation_value(file: &File<'_>, found: &mut Vec<Violation>) {
    for (_, node) in file.nodes() {
        let Data::Annotation { ty, args, .. } = &node.data else {
            continue;
        };
        let [arg] = args.as_slice() else {
            continue;
        };
        let is_value = matches!(file.data(*arg), Data::Assignment { target, .. }
            if matches!(file.data(*target), Data::Identifier { name: "value" }));
        if let Some(open) = file.next(file.ast[*ty].end).filter(|_| is_value) {
            let message = "Avoid the use of value in annotations when its the only element";
            report(file, found, ANNOTATION, (open.start, node.end), message);
        }
    }
}

pub(crate) fn annotation_values(options: &mut Options<'_>) -> Check {
    _ = options.flag("java7Compatibility", false);
    Box::new(unnecessary_annotation_value)
}

pub(super) fn unnecessary_constructor(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, class) in tree::classes(file) {
        let is_enum = class.kind == ClassKind::Enum && !class.name.is_empty();
        if !is_enum && !tree::is_regular_class(class) {
            continue;
        }
        let mut constructors = class.members.iter().filter_map(|member| {
            let method = tree::method(file, *member)?;
            method.constructor.then_some((*member, method))
        });
        let (Some((constructor, method)), None) = (constructors.next(), constructors.next()) else {
            continue;
        };
        let visibility = tree::visibility(file, constructor);
        let has_default_visibility = if is_enum {
            visibility == Visibility::Private
        } else {
            visibility == tree::visibility(file, id)
        };
        if method.params.is_empty()
            && method.throws.is_empty()
            && has_default_visibility
            && !is_annotated(file, constructor, &INJECTED)
            && method.body.is_some_and(|body| calls_only_super(file, body))
            && !comments::has_javadoc(file, file.ast[constructor].start)
        {
            let span = tree::name_span(file, constructor);
            let message =
                "Avoid unnecessary constructors - the compiler will generate these for you";
            report(file, found, CONSTRUCTOR, span, message);
        }
    }
}

fn calls_only_super(file: &File<'_>, body: Id) -> bool {
    match tree::block(file, body) {
        Some([]) => true,
        Some([only]) => {
            let Data::ExpressionStatement { expr } = file.data(*only) else {
                return false;
            };
            matches!(file.data(*expr), Data::MethodInvocation { select, args, .. }
            if args.is_empty() && matches!(
                file.data(*select),
                Data::Identifier { name: "super" } | Data::MemberSelect { name: "super", .. }
            ))
        }
        _ => false,
    }
}

struct Checked<'f, 's> {
    file: &'f File<'s>,
    span: Span,
    kind: &'static str,
    name: String,
    declared: Flags,
}

impl Checked<'_, '_> {
    fn report(&self, found: &mut Vec<Violation>, modifiers: &[(Flags, &str)], why: &str) {
        let present: Vec<&str> = modifiers
            .iter()
            .filter(|(flag, _)| self.declared.contains(*flag))
            .map(|(_, text)| *text)
            .collect();
        if present.is_empty() {
            return;
        }
        let plural = if present.len() > 1 { "s" } else { "" };
        let message = format!(
            "Unnecessary modifier{plural} '{}' on {} '{}': {why}",
            present.join(" "),
            self.kind,
            self.name
        );
        report(self.file, found, MODIFIER, self.span, message);
    }

    fn report_in_interface(
        &self,
        found: &mut Vec<Violation>,
        owner: Option<&Class<'_>>,
        modifiers: &[(Flags, &str)],
    ) {
        if let Some(owner) = owner.filter(|owner| tree::is_interface(owner)) {
            let why = format!(
                "the {} is declared in an {} type",
                self.kind,
                class_kind(owner)
            );
            self.report(found, modifiers, &why);
        }
    }
}

const fn class_kind(class: &Class<'_>) -> &'static str {
    match class.kind {
        ClassKind::Interface => "interface",
        ClassKind::Annotation => "annotation",
        ClassKind::Enum => "enum",
        ClassKind::Record => "record",
        ClassKind::Class | ClassKind::Implicit => "class",
    }
}

const PUBLIC: (Flags, &str) = (Flags::PUBLIC, "public");
const PRIVATE: (Flags, &str) = (Flags::PRIVATE, "private");
const ABSTRACT: (Flags, &str) = (Flags::ABSTRACT, "abstract");
const STATIC: (Flags, &str) = (Flags::STATIC, "static");
const LAST: (Flags, &str) = (Flags::FINAL, "final");

pub(super) fn unnecessary_modifier(file: &File<'_>, found: &mut Vec<Violation>) {
    for (id, node) in file.nodes() {
        let Some(modifiers) = tree::modifiers(file, id) else {
            continue;
        };
        let declared = tree::flags(file, modifiers);
        if declared.is_empty() {
            continue;
        }
        let owner = tree::enclosing_class(file, id);
        let owner_class = owner.and_then(|owner| tree::class(file, owner));
        let checked = |kind, name| Checked {
            file,
            span: tree::name_span(file, id),
            kind,
            name,
            declared,
        };
        match &node.data {
            Data::Class(class) if !class.name.is_empty() => {
                let checked = checked(class_kind(class), class.name.to_owned());
                class_modifiers(
                    &checked,
                    found,
                    class,
                    tree::is_nested(file, id),
                    owner_class,
                );
            }
            Data::Method(method) if method.constructor => {
                if !method.compact && owner_class.is_some_and(|owner| owner.kind == ClassKind::Enum)
                {
                    let checked = checked("constructor", tree::signature(file, method));
                    checked.report(
                        found,
                        &[PRIVATE],
                        "enum constructors are implicitly private",
                    );
                }
            }
            Data::Method(method) => {
                let checked = checked("method", method.name.to_owned());
                checked.report_in_interface(found, owner_class, &[PUBLIC, ABSTRACT]);
                if !declared.contains(Flags::FINAL)
                    || is_annotated(file, id, &["java.lang.SafeVarargs"])
                {
                    continue;
                }
                let why = if declared.contains(Flags::PRIVATE) {
                    "private methods cannot be overridden"
                } else if owner_class.is_some_and(tree::is_anonymous) {
                    "an anonymous class cannot be extended"
                } else if owner
                    .is_some_and(|owner| tree::effective(file, owner).contains(Flags::FINAL))
                {
                    "the method is already in a final class"
                } else {
                    continue;
                };
                checked.report(found, &[LAST], why);
            }
            Data::Variable(variable) => match tree::role(file, id) {
                Role::Field if tree::is_first_declarator(file, id) => {
                    let checked = checked("field", variable.name.to_owned());
                    checked.report_in_interface(found, owner_class, &[PUBLIC, STATIC, LAST]);
                }
                Role::Resource => {
                    let mut checked = checked("resource specification", variable.name.to_owned());
                    if let Some(init) = variable.init {
                        checked.span = (node.start, file.ast[init].end);
                    }
                    let why = "resource specifications are implicitly final";
                    checked.report(found, &[LAST], why);
                }
                _ => {}
            },
            _ => {}
        }
    }
}

fn class_modifiers(
    checked: &Checked<'_, '_>,
    found: &mut Vec<Violation>,
    class: &Class<'_>,
    is_nested: bool,
    owner: Option<&Class<'_>>,
) {
    match class.kind {
        ClassKind::Enum => {
            checked.report_in_interface(found, owner, &[PUBLIC]);
            checked.report(found, &[STATIC], "nested enums are implicitly static");
        }
        ClassKind::Annotation => {
            let why = "annotations types are implicitly abstract";
            checked.report(found, &[ABSTRACT], why);
            if is_nested {
                checked.report_in_interface(found, owner, &[PUBLIC]);
                let why = "nested annotation types are implicitly static";
                checked.report(found, &[STATIC], why);
            }
        }
        ClassKind::Record => {
            checked.report(found, &[STATIC], "records are implicitly static");
            checked.report(found, &[LAST], "records are implicitly final");
        }
        ClassKind::Class | ClassKind::Interface => {
            let is_interface = class.kind == ClassKind::Interface;
            if is_interface {
                let why = "interface types are implicitly abstract";
                checked.report(found, &[ABSTRACT], why);
            }
            if is_nested {
                checked.report_in_interface(found, owner, &[PUBLIC, STATIC]);
                if is_interface && !owner.is_some_and(tree::is_interface) {
                    let why = "member interfaces are implicitly static";
                    checked.report(found, &[STATIC], why);
                }
            }
        }
        ClassKind::Implicit => {}
    }
}

pub(super) fn useless_qualified_this(file: &File<'_>, found: &mut Vec<Violation>) {
    let mut nearest = None;
    for (id, node) in file.nodes() {
        let Data::MemberSelect { expr, name: "this" } = node.data else {
            continue;
        };
        let nearest = nearest.get_or_insert_with(|| {
            tree::nearest(
                file,
                |_, data| matches!(data, Data::Class(class) if class.kind != ClassKind::Implicit),
            )
        });
        let owner = tree::lookup(nearest, id).and_then(|owner| tree::class(file, owner));
        if owner.is_some_and(|owner| tree::simple_name(file, expr) == Some(owner.name)) {
            let message = "Useless qualified this usage in the same class.";
            report(file, found, THIS, tree::span(file, expr), message);
        }
    }
}
