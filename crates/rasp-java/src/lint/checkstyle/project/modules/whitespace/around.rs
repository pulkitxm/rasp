use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::project::source::{Source, is_space};
use crate::lint::checkstyle::tree::{Kind, Ref};

const DEFAULT: &[Kind] = &[
    Kind::Assign,
    Kind::Band,
    Kind::BandAssign,
    Kind::Bor,
    Kind::BorAssign,
    Kind::Bsr,
    Kind::BsrAssign,
    Kind::Bxor,
    Kind::BxorAssign,
    Kind::Colon,
    Kind::Div,
    Kind::DivAssign,
    Kind::DoWhile,
    Kind::Equal,
    Kind::Ge,
    Kind::Gt,
    Kind::Lambda,
    Kind::Land,
    Kind::Lcurly,
    Kind::Le,
    Kind::LiteralCatch,
    Kind::LiteralDo,
    Kind::LiteralElse,
    Kind::LiteralFinally,
    Kind::LiteralFor,
    Kind::LiteralIf,
    Kind::LiteralReturn,
    Kind::LiteralSwitch,
    Kind::LiteralSynchronized,
    Kind::LiteralTry,
    Kind::LiteralWhile,
    Kind::Lor,
    Kind::Lt,
    Kind::Minus,
    Kind::MinusAssign,
    Kind::Mod,
    Kind::ModAssign,
    Kind::NotEqual,
    Kind::Plus,
    Kind::PlusAssign,
    Kind::Question,
    Kind::Rcurly,
    Kind::Sl,
    Kind::Slist,
    Kind::SlAssign,
    Kind::Sr,
    Kind::SrAssign,
    Kind::Star,
    Kind::StarAssign,
    Kind::LiteralAssert,
    Kind::TypeExtensionAnd,
    Kind::LiteralWhen,
];

const MORE: &[Kind] = &[
    Kind::WildcardType,
    Kind::GenericStart,
    Kind::GenericEnd,
    Kind::Ellipsis,
    Kind::ArrayInit,
];

#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent setting or fact"
)]
struct Allowed {
    catches: bool,
    constructors: bool,
    lambdas: bool,
    loops: bool,
    methods: bool,
    switches: bool,
    types: bool,
    for_colons: bool,
}

pub(super) fn whitespace_around(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(DEFAULT, MORE);
    let allowed = Allowed {
        catches: options.flag("allowEmptyCatches", false),
        constructors: options.flag("allowEmptyConstructors", false),
        lambdas: options.flag("allowEmptyLambdas", false),
        loops: options.flag("allowEmptyLoops", false),
        methods: options.flag("allowEmptyMethods", false),
        switches: options.flag("allowEmptySwitchBlockStatements", false),
        types: options.flag("allowEmptyTypes", false),
        for_colons: options.flag("ignoreEnhancedForColon", true),
    };
    Box::new(move |source, found| {
        for at in source.tree.walk() {
            if !kinds.has(source.kind(at))
                || source.start(at) == source.end(at)
                || is_exempt(source, at, &allowed)
            {
                continue;
            }
            let before = source.char_before(source.start(at));
            let after = source.char_after(source.end(at));
            let touches_before =
                before.is_some_and(|before| !is_space(before)) && !is_free_before(source, at);
            let touches_after = after
                .is_some_and(|after| !is_space(after) && !may_touch(source, at, after))
                && !is_empty_constructor(source, at, &allowed);
            let place = match (touches_before, touches_after) {
                (true, _) => "before",
                (_, true) => "after",
                _ => continue,
            };
            let text = source.text(at);
            found.node(source, at, format!("Put a space {place} `{text}`"));
        }
    })
}

fn may_touch(source: &Source<'_, '_>, at: Ref, after: char) -> bool {
    match source.kind(at) {
        Kind::LiteralReturn => source.is(source.first(at), Kind::Semi),
        Kind::Rcurly => matches!(after, ')' | ';' | ',' | '.') || closes_initializer(source, at),
        Kind::Lcurly => source.is(source.next(at), Kind::InstanceInit),
        Kind::ArrayInit => true,
        _ => false,
    }
}

fn is_initializer_brace(source: &Source<'_, '_>, block: Option<Ref>) -> bool {
    block.is_some_and(|block| source.parent_kind(block) == Some(Kind::InstanceInit))
}

fn closes_initializer(source: &Source<'_, '_>, at: Ref) -> bool {
    let holder = source.parent(at).and_then(|block| source.parent(block));
    holder.is_some_and(|holder| {
        source.kind(holder) == Kind::InstanceInit && source.is(source.next(holder), Kind::Rcurly)
    })
}

fn is_empty_constructor(source: &Source<'_, '_>, at: Ref, allowed: &Allowed) -> bool {
    allowed.constructors
        && source.kind(at) == Kind::Slist
        && is_constructor(source.parent_kind(at))
        && is_empty_body(source, at)
}

const fn is_constructor(kind: Option<Kind>) -> bool {
    matches!(kind, Some(Kind::CtorDef | Kind::CompactCtorDef))
}

fn is_free_before(source: &Source<'_, '_>, at: Ref) -> bool {
    match source.kind(at) {
        Kind::Slist => is_initializer_brace(source, Some(at)),
        Kind::Rcurly => source.is(source.previous(at), Kind::InstanceInit),
        _ => false,
    }
}

fn is_exempt(source: &Source<'_, '_>, at: Ref, allowed: &Allowed) -> bool {
    let parent = source.parent(at);
    let parent_kind = source.parent_kind(at);
    match source.kind(at) {
        Kind::Colon => match parent_kind {
            Some(Kind::LiteralCase | Kind::LiteralDefault) => true,
            Some(Kind::ForEachClause) => allowed.for_colons,
            _ => false,
        },
        Kind::Star => parent_kind == Some(Kind::Dot),
        Kind::LiteralSwitch => parent_kind == Some(Kind::Expr),
        Kind::Rcurly
            if matches!(
                parent_kind,
                Some(Kind::ArrayInit | Kind::AnnotationArrayInit)
            ) =>
        {
            true
        }
        Kind::Rcurly | Kind::Slist | Kind::Lcurly => {
            let body = if source.kind(at) == Kind::Slist {
                Some(at)
            } else {
                parent
            };
            let is_constructor = is_constructor(source.parent_kind(at));
            !(source.kind(at) == Kind::Slist && is_constructor)
                && body.is_some_and(|body| {
                    is_empty_body(source, body) && allows(source, body, allowed)
                })
        }
        _ => false,
    }
}

fn is_empty_body(source: &Source<'_, '_>, body: Ref) -> bool {
    let close = source.last(body);
    close.is_some_and(|close| {
        let before = source.file.previous(source.start(close));
        before.is_some_and(|before| source.file.token_text(before) == "{")
    })
}

fn allows(source: &Source<'_, '_>, body: Ref, allowed: &Allowed) -> bool {
    if matches!(source.kind(body), Kind::Objblock | Kind::LiteralSwitch) {
        return allowed.types;
    }
    match source.parent_kind(body) {
        Some(Kind::LiteralCatch) => allowed.catches,
        Some(Kind::CtorDef | Kind::CompactCtorDef) => allowed.constructors,
        Some(Kind::Lambda) => allowed.lambdas,
        Some(Kind::LiteralFor | Kind::LiteralWhile | Kind::LiteralDo) => allowed.loops,
        Some(Kind::MethodDef) => allowed.methods,
        Some(Kind::SwitchRule) => allowed.switches,
        Some(Kind::Slist) => {
            let group = source
                .parent(body)
                .and_then(|list| source.parent_kind(list));
            allowed.switches && group == Some(Kind::CaseGroup)
        }
        _ => false,
    }
}
