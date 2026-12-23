use std::collections::BTreeSet;

use super::super::super::super::tree::{Kind, Ref};
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::Check;

const ANNOTATIONS: &str =
    "com.google.common.annotations.VisibleForTesting, org.junit.ClassRule, org.junit.Rule";
const CLASSES: &str = "java.io.File, java.lang.Boolean, java.lang.Byte, java.lang.Character, \
    java.lang.Double, java.lang.Float, java.lang.Integer, java.lang.Long, java.lang.Short, \
    java.lang.StackTraceElement, java.lang.String, java.math.BigDecimal, java.math.BigInteger, \
    java.net.Inet4Address, java.net.Inet6Address, java.net.InetSocketAddress, java.net.URI, \
    java.net.URL, java.util.Locale, java.util.UUID";

const PRIMITIVES: [Kind; 8] = [
    Kind::LiteralBoolean,
    Kind::LiteralByte,
    Kind::LiteralChar,
    Kind::LiteralShort,
    Kind::LiteralInt,
    Kind::LiteralLong,
    Kind::LiteralFloat,
    Kind::LiteralDouble,
];

struct Names {
    full: Vec<String>,
    short: BTreeSet<String>,
}

fn last(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

impl Names {
    fn new(source: &Source<'_, '_>, full: &[String]) -> Self {
        let mut short: BTreeSet<String> = full.iter().map(|name| last(name).to_owned()).collect();
        for import in source.all(Kind::Import) {
            let name = source.first(import).map(|name| source.dotted(name));
            if let Some(name) = name.filter(|name| !full.contains(name)) {
                _ = short.remove(last(&name));
            }
        }
        Self {
            full: full.to_vec(),
            short,
        }
    }

    fn has(&self, name: &str) -> bool {
        if name.contains('.') {
            self.full.iter().any(|full| full == name)
        } else {
            self.short.contains(name)
        }
    }

    fn allows(&self, source: &Source<'_, '_>, ty: Ref) -> bool {
        let Some(name) = source.first(ty) else {
            return false;
        };
        if PRIMITIVES.contains(&source.kind(name)) {
            return true;
        }
        let arguments = source.child(ty, Kind::TypeArguments);
        let arguments = arguments.or_else(|| source.child(name, Kind::TypeArguments));
        self.has(&source.dotted(name))
            && arguments.is_none_or(|all| {
                let mut arguments = source
                    .children(all)
                    .filter(|at| source.kind(*at) == Kind::TypeArgument);
                arguments.all(|argument| self.allows_argument(source, argument))
            })
    }

    fn allows_argument(&self, source: &Source<'_, '_>, argument: Ref) -> bool {
        let bounds = source.child(argument, Kind::TypeUpperBounds);
        let bounds = bounds.or_else(|| source.child(argument, Kind::TypeLowerBounds));
        source
            .first(bounds.unwrap_or(argument))
            .is_some_and(|name| self.has(&source.dotted(name)))
    }
}

#[expect(
    clippy::similar_names,
    reason = "the names follow the terms of the grammar"
)]
pub(super) fn visibility_modifier(options: &mut Options<'_>) -> Check {
    let allows_protected = options.flag("protectedAllowed", false);
    let allows_package = options.flag("packageAllowed", false);
    let allows_final = options.flag("allowPublicFinalFields", false);
    let allows_immutable = options.flag("allowPublicImmutableFields", false);
    let ignored = options.pattern("publicMemberPattern", "^serialVersionUID$");
    let annotations = options.words("ignoreAnnotationCanonicalNames", ANNOTATIONS);
    let classes = options.words("immutableClassCanonicalNames", CLASSES);
    Box::new(move |source, found| {
        let annotations = Names::new(source, &annotations);
        let classes = Names::new(source, &classes);
        for at in source.all(Kind::VariableDef) {
            let Some(body) = source
                .parent(at)
                .filter(|up| source.kind(*up) == Kind::Objblock)
            else {
                continue;
            };
            let owner = source.parent(body);
            let modifiers = source.child(at, Kind::Modifiers);
            let has = |kind| modifiers.is_some_and(|modifiers| source.has(modifiers, kind));
            let is_public = has(Kind::LiteralPublic);
            let is_protected = has(Kind::LiteralProtected);
            let is_package = !is_public && !is_protected;
            let is_final = has(Kind::Final);
            let is_exempt = || {
                source.annotations(at).any(|annotation| {
                    let name = source.annotation_name(annotation);
                    annotations.has(&name) || annotations.full.contains(&name)
                })
            };
            let is_immutable = || {
                let in_final = source.is(owner, Kind::EnumDef)
                    || owner.is_some_and(|owner| source.has_modifier(owner, Kind::Final));
                let ty = source.child(at, Kind::Type);
                in_final && ty.is_some_and(|ty| classes.allows(source, ty))
            };
            if source.is(owner, Kind::InterfaceDef)
                || source.is(owner, Kind::AnnotationDef)
                || has(Kind::LiteralPrivate)
                || (is_package && allows_package)
                || (is_protected && allows_protected)
                || (is_final && (has(Kind::LiteralStatic) || allows_final))
                || (is_public && ignored.finds(source.name(at)))
                || (is_final && allows_immutable && is_immutable())
                || is_exempt()
            {
                continue;
            }
            if let Some(name) = source.child(at, Kind::Ident) {
                let message = format!("Make `{}` private and add accessors", source.text(name));
                found.node(source, name, message);
            }
        }
    })
}
