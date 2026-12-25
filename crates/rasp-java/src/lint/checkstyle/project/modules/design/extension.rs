use super::super::super::super::tree::{Kind, Ref};
use super::super::super::options::Options;
use super::super::super::pattern::Pattern;
use super::super::super::source::Source;
use super::Check;

struct Rules {
    annotations: Vec<String>,
    phrase: Pattern,
}

pub(super) fn design_for_extension(options: &mut Options<'_>) -> Check {
    let rules = Rules {
        annotations: options.words(
            "ignoredAnnotations",
            "After, AfterClass, Before, BeforeClass, Test",
        ),
        phrase: options.pattern("requiredJavadocPhrase", ".*"),
    };
    Box::new(move |source, found| {
        for class in source.all(Kind::ClassDef) {
            let Some(body) = source
                .child(class, Kind::Objblock)
                .filter(|_| can_be_extended(source, class))
            else {
                continue;
            };
            for method in source.children(body) {
                if source.kind(method) == Kind::MethodDef && rules.is_open(source, method) {
                    let message = "Make this method final, abstract or empty, or document it";
                    found.node(source, method, message);
                }
            }
        }
    })
}

const OWNERS: [Kind; 6] = [
    Kind::LiteralNew,
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::RecordDef,
    Kind::AnnotationDef,
];

fn is_visible(source: &Source<'_, '_>, declaration: Ref) -> bool {
    let owner = source.above(declaration, &OWNERS);
    let is_implicit = source.is(owner, Kind::InterfaceDef) || source.is(owner, Kind::AnnotationDef);
    source.has_modifier(declaration, Kind::LiteralPublic)
        || source.has_modifier(declaration, Kind::LiteralProtected)
        || (is_implicit && !source.has_modifier(declaration, Kind::LiteralPrivate))
}

fn can_be_extended(source: &Source<'_, '_>, class: Ref) -> bool {
    let mut owners = source
        .tree
        .ancestors(class)
        .filter(|above| OWNERS.contains(&source.kind(*above)));
    let is_reachable =
        owners.all(|above| source.kind(above) != Kind::LiteralNew && is_visible(source, above));
    let body = source.child(class, Kind::Objblock);
    let mut constructors = body
        .into_iter()
        .flat_map(|body| source.children(body))
        .filter(|at| source.kind(*at) == Kind::CtorDef)
        .peekable();
    is_reachable
        && is_visible(source, class)
        && !source.has_modifier(class, Kind::Final)
        && (constructors.peek().is_none()
            || constructors.any(|at| !source.has_modifier(at, Kind::LiteralPrivate)))
}

impl Rules {
    fn is_open(&self, source: &Source<'_, '_>, method: Ref) -> bool {
        let is_closed = [
            Kind::LiteralPrivate,
            Kind::LiteralStatic,
            Kind::Final,
            Kind::Abstract,
        ];
        let is_closed = is_closed
            .into_iter()
            .any(|kind| source.has_modifier(method, kind));
        let has_content = match source.child(method, Kind::Slist) {
            Some(body) => !source.is(source.first(body), Kind::Rcurly),
            None => source.has_modifier(method, Kind::LiteralNative),
        };
        !is_closed
            && has_content
            && !doc(source, method).is_some_and(|doc| self.phrase.finds(doc))
            && !source.annotations(method).any(|at| {
                let name = source.child(at, Kind::Dot).unwrap_or(at);
                let name = source.name(name);
                self.annotations.iter().any(|known| known == name)
            })
    }
}

fn doc<'s>(source: &Source<'_, 's>, method: Ref) -> Option<&'s str> {
    let modifiers = source.child(method, Kind::Modifiers);
    if let Some(first) = modifiers.and_then(|modifiers| source.first(modifiers)) {
        return source.doc_before(source.leftmost(first));
    }
    if source.has(method, Kind::TypeParameters) {
        return None;
    }
    let ty = source.child(method, Kind::Type)?;
    let name = source.first(ty)?;
    let arguments = source.child(ty, Kind::TypeArguments);
    let arguments = arguments.or_else(|| source.child(name, Kind::TypeArguments));
    let end = match arguments {
        Some(arguments) => source.start(arguments),
        None => source.start(source.child(method, Kind::Ident)?),
    };
    let tokens = source.file.tokens(source.leftmost(ty), end).iter();
    tokens
        .map(|token| token.start)
        .find_map(|at| source.doc_before(at))
}
