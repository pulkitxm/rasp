use crate::ast::{Class, ClassKind, Data, Flags, Id, Method};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::File;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::suppress::Anchors;
use crate::lint::pmd::tree::{self, Visibility};
use crate::token::TokenKind;

const FIELDS: Kind = ("TooManyFields", 3);
const IMPORTS: Kind = ("ExcessiveImports", 3);
const METHODS: Kind = ("TooManyMethods", 3);
const PARAMETERS: Kind = ("ExcessiveParameterList", 3);
const PUBLIC: Kind = ("ExcessivePublicCount", 3);
const STRINGS: Kind = ("UseObjectForClearerAPI", 3);

const fn is_class_declaration(class: &Class<'_>) -> bool {
    !tree::is_anonymous(class) && matches!(class.kind, ClassKind::Class | ClassKind::Interface)
}

fn limited(options: &mut Options<'_>, name: &'static str, default: usize) -> usize {
    let limit = options.number(name, default);
    if !(1..=1000).contains(&limit) {
        options.refuse(name);
    }
    limit
}

pub(super) fn fields(options: &mut Options<'_>) -> Check {
    let limit = limited(options, "maxfields", 15);
    Box::new(move |file, found| {
        for (id, class) in tree::classes(file) {
            if !is_class_declaration(class) {
                continue;
            }
            let count = tree::runs(file, &class.members).filter(|run| {
                run.first().is_some_and(|first| {
                    let flags = tree::effective(file, *first);
                    tree::variable(file, *first).is_some()
                        && !flags.contains(Flags::FINAL)
                        && !flags.contains(Flags::STATIC)
                })
            });
            if count.count() > limit {
                let span = tree::name_span(file, id);
                report(file, found, FIELDS, span, "Too many fields");
            }
        }
    })
}

pub(super) fn methods(options: &mut Options<'_>) -> Check {
    let limit = limited(options, "maxmethods", 10);
    Box::new(move |file, found| {
        for (id, class) in tree::classes(file) {
            let members = || {
                class
                    .members
                    .iter()
                    .filter_map(|id| tree::method(file, *id))
            };
            if is_class_declaration(class)
                && members().filter(|method| counts(file, method)).count() > limit
            {
                let span = tree::name_span(file, id);
                let message = "This class has too many methods, consider refactoring it.";
                report(file, found, METHODS, span, message);
            }
        }
    })
}

#[expect(
    clippy::nonminimal_bool,
    reason = "the written form follows the rule it checks"
)]
fn counts(file: &File<'_>, method: &Method<'_>) -> bool {
    let is_accessor = ["get", "set", "is"]
        .iter()
        .any(|prefix| method.name.starts_with(prefix));
    let is_short = || {
        let statements = method.body.and_then(|body| tree::block(file, body));
        tree::runs(file, statements.unwrap_or_default())
            .nth(1)
            .is_none()
    };
    !method.constructor && !(is_accessor && is_short())
}

pub(super) fn strings(_: &mut Options<'_>) -> Check {
    Box::new(|file, found| {
        for (id, method) in tree::methods(file) {
            if method.constructor || !tree::effective(file, id).contains(Flags::PUBLIC) {
                continue;
            }
            let params = method.params.iter();
            let strings = params.filter(|param| file.types().is_a(**param, "java.lang.String"));
            if strings.count() > 3 {
                let message = "Rather than using a lot of String arguments, consider using a container object for those values.";
                report(file, found, STRINGS, tree::name_span(file, id), message);
            }
        }
    })
}

pub(super) fn imports(options: &mut Options<'_>) -> Check {
    let limit = super::positive(options, "minimum", 30);
    Box::new(move |file, found| {
        let Data::CompilationUnit { imports, .. } = file.data(file.root) else {
            return;
        };
        let is_import = |id: &&Id| matches!(file.data(**id), Data::Import { .. });
        let imports: Vec<Id> = imports.iter().filter(is_import).copied().collect();
        if let (Some(first), Some(last)) = (imports.first(), imports.last())
            && imports.len() >= limit
            && !Anchors::new(file).hides_unit(IMPORTS.0)
        {
            let message = format!(
                "A high number of imports ({}) can indicate a high degree of coupling within an object; current threshold is {}.",
                super::number(imports.len()),
                super::number(limit)
            );
            let span = (tree::span(file, *first).0, tree::span(file, *last).1);
            report(file, found, IMPORTS, span, message);
        }
    })
}

pub(super) fn parameters(options: &mut Options<'_>) -> Check {
    let limit = super::positive(options, "minimum", 10);
    Box::new(move |file, found| {
        for (id, method) in tree::methods(file) {
            let is_private =
                method.constructor && tree::visibility(file, id) == Visibility::Private;
            if method.params.len() >= limit
                && !method.compact
                && !is_private
                && let Some(span) = parameter_list(file, id)
            {
                let message = format!(
                    "Avoid long parameter lists ({} parameters - threshold is {}).",
                    super::number(method.params.len()),
                    super::number(limit)
                );
                report(file, found, PARAMETERS, span, message);
            }
        }
    })
}

fn parameter_list(file: &File<'_>, id: Id) -> Option<Span> {
    let (_, name) = tree::name_span(file, id);
    let tokens = file.tokens(name, file.ast[id].end);
    let mut depth = 0_usize;
    for token in tokens {
        match token.kind {
            TokenKind::LeftParen => depth += 1,
            TokenKind::RightParen if depth == 1 => {
                return Some((tokens.first()?.start, token.end));
            }
            TokenKind::RightParen => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

pub(super) fn public_members(options: &mut Options<'_>) -> Check {
    let limit = super::positive(options, "minimum", 45);
    Box::new(move |file, found| {
        for (id, class) in tree::classes(file) {
            let runs = tree::runs(file, &class.members);
            let count = runs
                .filter(|run| run.first().is_some_and(|first| is_public(file, *first)))
                .count();
            if count >= limit {
                let message = format!(
                    "This class has {} public methods and attributes; current threshold is {}.",
                    super::number(count),
                    super::number(limit)
                );
                report(file, found, PUBLIC, tree::name_span(file, id), message);
            }
        }
    })
}

fn is_public(file: &File<'_>, member: Id) -> bool {
    let flags = tree::effective(file, member);
    let is_field = tree::variable(file, member).is_some_and(|variable| !variable.enum_constant);
    let is_constant = flags.contains(Flags::STATIC) && flags.contains(Flags::FINAL);
    flags.contains(Flags::PUBLIC) && !(is_field && is_constant)
}
