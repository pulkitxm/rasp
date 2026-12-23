use crate::ast::{Data, Id};
use crate::lint::checkstyle::project::Options;
use crate::lint::pmd::project::Check;
use crate::lint::pmd::report::{Kind, Span, report};
use crate::lint::pmd::testing::is_void;
use crate::lint::pmd::tree::{self, Role};
use crate::lint::pmd::types::{ClassId, NameKind, access};
use crate::lint::pmd::typing::{declared_nodes, is_exactly};
use crate::lint::pmd::{File, Violation};
use crate::token::{Token, TokenKind};
use std::cell::OnceCell;
use std::collections::BTreeMap;

const RULE: Kind = ("ModifierOrder", 1);

const KEYWORDS: [&str; 14] = [
    "public",
    "protected",
    "private",
    "abstract",
    "default",
    "static",
    "final",
    "sealed",
    "non-sealed",
    "transient",
    "volatile",
    "synchronized",
    "native",
    "strictfp",
];

const BEFORE_TYPE: &str = " Type annotations should be placed before the type they qualify.";
const TYPES_FIRST: &str = " Type annotations should be placed before modifiers.";
const OTHERS_FIRST: &str = " Non-type annotations should be placed before modifiers.";

const DECLARATION_PACKAGES: [&str; 3] = [
    "org.checkerframework.dataflow.",
    "org.checkerframework.framework.",
    "org.checkerframework.common.util.",
];

const DECLARATION_ONLY: &[&str] = &[
    "ReturnsReceiver",
    "FormatMethod",
    "ReturnsFormat",
    "PolyUIEffect",
    "PolyUIType",
    "SafeEffect",
    "SafeType",
    "UIEffect",
    "UIPackage",
    "UIType",
    "I18nChecksFormat",
    "I18nMakeFormat",
    "I18nValidFormat",
    "HasSubsequence",
    "NotOnlyInitialized",
    "CompareToMethod",
    "EqualsMethod",
    "FindDistinct",
    "InternMethod",
    "UsesObjectEquals",
    "Holding",
    "LockingFree",
    "MayReleaseLocks",
    "ReleasesNoLocks",
    "CreatesMustCallFor",
    "CreatesMustCallFor$List",
    "InheritableMustCall",
    "NotOwning",
    "Owning",
    "AssertNonNullIfNonNull",
    "OptionalCreator",
    "OptionalEliminator",
    "OptionalPropagator",
    "PartialRegex",
    "MixedUnits",
    "ForName",
    "GetClass",
    "GetConstructor",
    "GetMethod",
    "Invoke",
    "NewInstance",
    "IntRangeFromGTENegativeOne",
    "IntRangeFromNonNegative",
    "IntRangeFromPositive",
    "MinLenFieldInvariant",
    "StaticallyExecutable",
    "UnitsMultiple",
    "UnitsRelations",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Anywhere,
    Declaration,
    Type,
}

#[derive(Clone, Copy)]
enum Modifier {
    Keyword(usize, Token),
    Annotation {
        id: Id,
        is_type: Option<bool>,
        after: Option<usize>,
    },
}

struct Annotations<'f, 's> {
    file: &'f File<'s>,
    nodes: OnceCell<BTreeMap<ClassId, Id>>,
}

pub(super) fn order(options: &mut Options<'_>) -> Check {
    let choices = [
        ("anywhere", Place::Anywhere),
        ("onDecl", Place::Declaration),
        ("ondecl", Place::Declaration),
        ("onType", Place::Type),
        ("ontype", Place::Type),
    ];
    let place = options.choice("typeAnnotations", Place::Anywhere, &choices);
    Box::new(move |file, found| {
        let annotations = Annotations {
            file,
            nodes: OnceCell::new(),
        };
        let mut previous = None;
        for (id, _) in file.nodes() {
            let modifiers = tree::modifiers(file, id);
            if modifiers.is_some() && modifiers != previous {
                check(file, id, place, &annotations, found);
                previous = modifiers;
            }
        }
    })
}

fn accepts_type_annotations(file: &File<'_>, owner: Id) -> bool {
    match file.data(owner) {
        Data::Method(method) => {
            if method.constructor {
                !method.compact
            } else {
                !is_void(file, method)
            }
        }
        Data::Variable(variable) => {
            let is_enum_constant = tree::role(file, owner) == Role::EnumConstant;
            !is_enum_constant && (variable.ty.is_some() || variable.is_var)
        }
        _ => false,
    }
}

fn type_params(file: &File<'_>, owner: Id) -> Option<Span> {
    let params = match file.data(owner) {
        Data::Class(class) => &class.type_params,
        Data::Method(method) => &method.type_params,
        _ => return None,
    };
    let start = tree::span(file, *params.first()?).0;
    let end = tree::span(file, *params.last()?).1;
    Some((file.previous(start)?.start, file.next(end)?.end))
}

fn check(
    file: &File<'_>,
    owner: Id,
    place: Place,
    annotations: &Annotations<'_, '_>,
    found: &mut Vec<Violation>,
) {
    let Some(modifiers) = tree::modifiers(file, owner) else {
        return;
    };
    let list = tree::annotations(file, modifiers);
    let node = &file.ast[modifiers];
    let params = type_params(file, owner);
    let end = params.map_or(node.end, |(start, _)| start.min(node.end));
    let accepts = accepts_type_annotations(file, owner);
    let mut last: Option<Modifier> = None;
    let mut at = node.start;
    let mut pending = list.iter().peekable();
    while let Some(token) = file.tokens(at, end).first().copied() {
        let next = match pending.next_if(|id| file.ast[**id].start == token.start) {
            Some(&id) => {
                at = file.ast[id].end;
                Modifier::Annotation {
                    id,
                    is_type: if accepts {
                        annotations.is_type(id)
                    } else {
                        Some(false)
                    },
                    after: match last {
                        Some(Modifier::Keyword(rank, _)) => Some(rank),
                        _ => None,
                    },
                }
            }
            None => {
                let Some(rank) = rank(file, token) else {
                    return;
                };
                at = keyword_end(file, token, rank);
                Modifier::Keyword(rank, token)
            }
        };
        if let Some(last) = last
            && let Some((span, message)) = compare(file, last, next, place)
        {
            report(file, found, RULE, span, message);
            return;
        }
        last = Some(next);
    }
    if place == Place::Type
        && let (Some((start, end)), Some(Modifier::Annotation { id, is_type, .. })) = (params, last)
        && is_type == Some(true)
    {
        let first = printed(file, id);
        let message = missorted(&first, file.text(start, end), BEFORE_TYPE);
        report(file, found, RULE, tree::span(file, id), message);
    }
}

fn rank(file: &File<'_>, token: Token) -> Option<usize> {
    if token.kind == TokenKind::At {
        return None;
    }
    let text = file.token_text(token);
    let text = if text == "non" { "non-sealed" } else { text };
    KEYWORDS.iter().position(|word| *word == text)
}

fn keyword_end(file: &File<'_>, token: Token, rank: usize) -> u32 {
    if KEYWORDS.get(rank) != Some(&"non-sealed") || file.token_text(token) != "non" {
        return token.end;
    }
    let dash = file.next(token.end).map_or(token.end, |dash| dash.end);
    file.next(dash).map_or(dash, |sealed| sealed.end)
}

fn word(rank: usize) -> &'static str {
    KEYWORDS.get(rank).copied().unwrap_or_default()
}

fn missorted(first: &str, second: &str, advice: &str) -> String {
    format!("Missorted modifiers `{first} {second}`.{advice}")
}

fn printed(file: &File<'_>, annotation: Id) -> String {
    let Data::Annotation { ty, args, .. } = file.data(annotation) else {
        return String::new();
    };
    let name = tree::simple_name(file, *ty).unwrap_or_default();
    let args = if args.is_empty() { "" } else { "(...)" };
    format!("@{name}{args}")
}

fn compare(
    file: &File<'_>,
    last: Modifier,
    next: Modifier,
    place: Place,
) -> Option<(Span, String)> {
    match (last, next) {
        (Modifier::Keyword(first, token), Modifier::Keyword(second, _)) => {
            (first > second).then(|| {
                let message = missorted(word(first), word(second), "");
                ((token.start, token.end), message)
            })
        }
        (Modifier::Keyword(first, token), Modifier::Annotation { id, is_type, .. }) => {
            if is_type != Some(false) && place != Place::Declaration {
                return None;
            }
            let advice = if is_type == Some(true) {
                TYPES_FIRST
            } else {
                OTHERS_FIRST
            };
            let message = missorted(word(first), &printed(file, id), advice);
            Some(((token.start, token.end), message))
        }
        (Modifier::Annotation { id, is_type, after }, Modifier::Keyword(second, _)) => {
            let is_type = is_type == Some(true);
            let before_type = || missorted(&printed(file, id), word(second), BEFORE_TYPE);
            let message = if is_type && place == Place::Type {
                before_type()
            } else {
                let after = after?;
                match (is_type, place) {
                    (true, Place::Declaration) => {
                        missorted(word(after), &printed(file, id), TYPES_FIRST)
                    }
                    (true, _) => before_type(),
                    (false, _) => missorted(word(after), &printed(file, id), OTHERS_FIRST),
                }
            };
            Some((tree::span(file, id), message))
        }
        (Modifier::Annotation { .. }, Modifier::Annotation { .. }) => None,
    }
}

impl Annotations<'_, '_> {
    fn is_type(&self, annotation: Id) -> Option<bool> {
        let file = self.file;
        let Data::Annotation { ty, .. } = file.data(annotation) else {
            return None;
        };
        let types = file.types();
        let class = types.class_of(types.type_of(*ty))?;
        let info = types.class(class);
        if info.is_unresolved {
            return None;
        }
        if info.flags & access::ANNOTATION == 0 {
            return Some(false);
        }
        let nodes = self.nodes.get_or_init(|| declared_nodes(file));
        match nodes.get(&class) {
            Some(node) => written_target(file, *node),
            None => Some(is_compiled_type_use(&info.binary)),
        }
    }
}

fn written_target(file: &File<'_>, declaration: Id) -> Option<bool> {
    let modifiers = tree::modifiers(file, declaration)?;
    let target = tree::annotations(file, modifiers).iter().find_map(|id| {
        let Data::Annotation { ty, args, .. } = file.data(*id) else {
            return None;
        };
        is_exactly(file, *ty, "java.lang.annotation.Target").then_some(args)
    });
    let Some(args) = target else {
        return Some(false);
    };
    let value = args.first().map(|arg| match file.data(*arg) {
        Data::Assignment { value, .. } => *value,
        _ => *arg,
    })?;
    match file.data(value) {
        Data::NewArray {
            initializers: Some(items),
            ..
        } => {
            let known: Option<Vec<bool>> =
                items.iter().map(|item| is_type_use(file, *item)).collect();
            Some(known?.contains(&true))
        }
        _ => is_type_use(file, value),
    }
}

fn is_type_use(file: &File<'_>, value: Id) -> Option<bool> {
    let types = file.types();
    let name = tree::simple_name(file, value)?;
    let is_known = types.name_kind(value) == NameKind::Variable
        && is_exactly(file, value, "java.lang.annotation.ElementType");
    is_known.then_some(name == "TYPE_USE")
}

fn is_compiled_type_use(binary: &str) -> bool {
    let (package, name) = binary.rsplit_once('.').unwrap_or(("", binary));
    match package {
        "org.jspecify.annotations" => matches!(name, "NonNull" | "Nullable"),
        "com.google.j2objc.annotations" => name == "WeakOuter",
        _ => {
            package.starts_with("org.checkerframework.")
                && (matches!(name, "PurityUnqualified" | "ReportUnqualified")
                    || !DECLARATION_PACKAGES
                        .iter()
                        .any(|other| binary.starts_with(other)))
                && !name.starts_with("Ensures")
                && !name.starts_with("Requires")
                && !DECLARATION_ONLY.contains(&name)
        }
    }
}
