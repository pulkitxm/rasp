use super::super::super::super::tree::{Kind, Ref};
use super::super::super::Check;
use super::super::super::options::Options;
use super::super::super::source::Source;
use super::only_tight;
use super::scope::{Access, Scope, Scopes, declared};
use super::types::TYPES;

pub(super) fn type_comment(options: &mut Options<'_>) -> Check {
    only_tight(options);
    let kinds = options.tokens(&TYPES, &[]);
    let scopes = Scopes::new(options, Scope::Public);
    let annotations = options.words("skipAnnotations", "Generated");
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if kinds.has(source.kind(at))
                && scopes.has(source, at)
                && !source.is_annotated(at, &annotations)
                && !source.comments().has(source, at)
                && !source.comments().docs.has_declaration(source.line(at))
            {
                let name = source.name(at);
                found.node(
                    source,
                    at,
                    format!("Document `{name}` with a Javadoc comment"),
                );
            }
        }
    })
}

pub(super) fn variable(options: &mut Options<'_>) -> Check {
    drop(options.tokens(&[Kind::EnumConstantDef], &[]));
    let access = Access::new(options);
    let ignored = options.optional_pattern("ignoreNamePattern");
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            let is_wanted = match source.kind(at) {
                Kind::EnumConstantDef => true,
                Kind::VariableDef => source.parent_kind(at) == Some(Kind::Objblock),
                _ => false,
            };
            if !is_wanted || is_in_code(source, at) {
                continue;
            }
            let owner = source.parent(at).and_then(|body| source.parent(body));
            let owner = owner.filter(|_| source.kind(at) == Kind::EnumConstantDef);
            let name = source.name(at);
            if name != "serialVersionUID"
                && access.has(declared(source, owner.unwrap_or(at)))
                && !ignored
                    .as_ref()
                    .is_some_and(|ignored| ignored.is_match(name))
                && !source.comments().has(source, at)
            {
                found.node(
                    source,
                    at,
                    format!("Document `{name}` with a Javadoc comment"),
                );
            }
        }
    })
}

fn is_in_code(source: &Source<'_, '_>, at: Ref) -> bool {
    source.tree.ancestors(at).any(|above| {
        matches!(
            source.kind(above),
            Kind::MethodDef
                | Kind::CtorDef
                | Kind::CompactCtorDef
                | Kind::InstanceInit
                | Kind::StaticInit
                | Kind::Lambda
        )
    })
}

pub(super) fn package(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        let is_package = source.file.path.replace('\\', "/");
        if is_package.rsplit('/').next() != Some("package-info.java") {
            return;
        }
        let mut tops = source.tree.children(source.tree.root());
        let package = tops.find(|at| source.kind(*at) == Kind::PackageDef);
        if let Some(at) = package
            && !source.comments().has(source, at)
        {
            found.node(source, at, "Document the package with a Javadoc comment");
        }
    })
}

#[expect(
    clippy::nonminimal_bool,
    reason = "the written form follows the rule it checks"
)]
pub(super) fn method(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(
        &[
            Kind::MethodDef,
            Kind::CtorDef,
            Kind::AnnotationFieldDef,
            Kind::CompactCtorDef,
        ],
        &[],
    );
    let scopes = Scopes::new(options, Scope::Public);
    let annotations = options.words("allowedAnnotations", "Override");
    let ignored = options.optional_pattern("ignoreMethodNamesRegex");
    let allows_property = options.flag("allowMissingPropertyJavadoc", false);
    let least = lines(options);
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !kinds.has(source.kind(at)) || !scopes.has_method(source, at) {
                continue;
            }
            let name = source.name(at);
            let is_ignored = ignored
                .as_ref()
                .is_some_and(|ignored| ignored.is_match(name));
            if !is_ignored
                && !(allows_property && is_property(source, at))
                && (source.kind(at) == Kind::AnnotationFieldDef
                    || height(source, at) > least && !source.is_annotated(at, &annotations))
                && !source.comments().has(source, at)
            {
                found.node(
                    source,
                    at,
                    format!("Document `{name}` with a Javadoc comment"),
                );
            }
        }
    })
}

fn lines(options: &mut Options<'_>) -> i64 {
    let least = options.text("minLineCount", "-1").trim().parse();
    least.unwrap_or_else(|_| {
        options.refuse("minLineCount");
        -1
    })
}

fn height(source: &Source<'_, '_>, at: Ref) -> i64 {
    let body = source.child(at, Kind::Slist);
    let end = body.and_then(|body| source.last(body));
    match body.zip(end) {
        Some((body, end)) if source.line(end) > source.line(body) => {
            i64::from(source.line(end) - source.line(body)) - 1
        }
        _ => 1,
    }
}

#[expect(
    clippy::similar_names,
    reason = "the names follow the terms of the grammar"
)]
fn is_property(source: &Source<'_, '_>, at: Ref) -> bool {
    let name = source.name(at);
    let has = |prefix: &str| {
        let rest = name.strip_prefix(prefix);
        rest.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_uppercase()))
    };
    let params = source.child(at, Kind::Parameters);
    let count = params.map_or(0, |params| source.tree.children(params).count());
    let is_setter = has("set") && count == 1;
    let is_getter = (has("get") || has("is")) && count == 0;
    if source.has(at, Kind::TypeParameters) || source.has(at, Kind::LiteralThrows) {
        return false;
    }
    let Some(first) = source
        .child(at, Kind::Slist)
        .and_then(|body| source.first(body))
    else {
        return false;
    };
    if is_getter {
        return source.kind(first) == Kind::LiteralReturn;
    }
    let after = source.next(first).and_then(|after| source.next(after));
    is_setter
        && source.is(after, Kind::Rcurly)
        && source.kind(first) == Kind::Expr
        && source.is(source.first(first), Kind::Assign)
}
