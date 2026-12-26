use std::collections::HashSet;

use super::super::options::Options;
use super::super::source::{Found, Source};
use super::super::xpath::Query;
use super::super::{Build, Check};
use crate::lint::checkstyle::tree::{Kind, Ref};
use crate::lint::checkstyle::{blocks, javadoc, naming, whitespace};
use crate::lint::{File, Finding};

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("ArrayBracketNoWhitespace", |_| {
        run(whitespace::array_brackets)
    }),
    ("AvoidModuleImport", module_import),
    ("ConstructorsDeclarationGrouping", constructors),
    ("GoogleMethodName", |_| run(naming::method_names)),
    ("GoogleNonConstantFieldName", field_name),
    ("GoogleRightCurly", |_| run(blocks::right_curly)),
    ("MatchXpath", match_xpath),
    ("MissingOverrideOnRecordAccessor", |_| {
        run(naming::accessors)
    }),
    ("ModuleDirectiveOrder", directive_order),
    ("MultilineCommentLeadingAsteriskPresence", |_| {
        run(javadoc::starless)
    }),
    ("TextBlockGoogleStyleFormatting", |_| {
        run(whitespace::text_blocks)
    }),
    ("WhitespaceBeforeEmptyBody", empty_body),
];

fn run(rule: fn(&File<'_>, &mut Vec<Finding>)) -> Check {
    Box::new(move |_, found| found.run(rule))
}

fn field_name(_: &mut Options<'_>) -> Check {
    Box::new(|source, found| {
        let mut all = Vec::new();
        naming::names(source.file, &mut all);
        all.retain(|finding| finding.rule == "GoogleNonConstantFieldName");
        found.append(|findings| findings.append(&mut all));
    })
}

fn module_import(options: &mut Options<'_>) -> Check {
    let excludes = options.words("excludes", "");
    let most = options.number("maxAllowedModuleImports", 0);
    Box::new(move |source, found| {
        for at in source.all(Kind::ModuleImport).skip(most) {
            let name = source.join(&source.full_name(at));
            if !excludes.contains(&name) {
                let message = format!("Import the classes of the module `{name}` one by one");
                found.node(source, at, message);
            }
        }
    })
}

fn constructors(options: &mut Options<'_>) -> Check {
    let by_count = options.flag("orderByIncreasingParameterCount", false);
    Box::new(move |source, found| {
        found.run(naming::constructors);
        if by_count {
            for block in source.all(Kind::Objblock) {
                by_parameter_count(source, block, found);
            }
        }
    })
}

fn by_parameter_count(source: &Source<'_, '_>, block: Ref, found: &mut Found<'_>) {
    let mut most = 0;
    let mut is_wrong = false;
    for at in source.children(block) {
        if !matches!(source.kind(at), Kind::CtorDef | Kind::CompactCtorDef) {
            continue;
        }
        let list = source.child(at, Kind::Parameters);
        let count = list.map_or(0, |list| source.count(list, Kind::ParameterDef));
        is_wrong |= count < most;
        most = count;
        if is_wrong {
            let message = "Order the constructors by their number of parameters";
            found.node(source, at, message);
        }
    }
}

fn match_xpath(options: &mut Options<'_>) -> Check {
    let query = options.given("query").filter(|text| !text.is_empty());
    let query = query.and_then(|text| {
        let query = Query::parse(text);
        if query.is_none() {
            options.refuse("query");
        }
        query
    });
    Box::new(move |source, found| {
        let Some(query) = &query else {
            return;
        };
        match query.select(source) {
            Ok(matches) => {
                for one in matches {
                    found.token(one.start, "The path query of the rules covers this code");
                }
            }
            Err(error) => found.give_up(error.offset, error.message),
        }
    })
}

fn directive_order(options: &mut Options<'_>) -> Check {
    let order = options.words("order", "requires, exports, opens, uses, provides");
    let ranks = naming::DIRECTIVES.map(|name| order.iter().position(|word| word == name));
    if ranks.iter().flatten().count() != order.len() {
        options.refuse("order");
    }
    let in_blocks = options.flag("validateBlockSeparation", true);
    Box::new(move |source, found| {
        found.append(|findings| naming::directives(source.file, ranks, in_blocks, findings));
    })
}

const BODIES: [Kind; 21] = [
    Kind::MethodDef,
    Kind::CtorDef,
    Kind::CompactCtorDef,
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::RecordDef,
    Kind::EnumDef,
    Kind::AnnotationDef,
    Kind::LiteralNew,
    Kind::LiteralDo,
    Kind::LiteralWhile,
    Kind::LiteralFor,
    Kind::LiteralIf,
    Kind::LiteralElse,
    Kind::StaticInit,
    Kind::LiteralTry,
    Kind::LiteralCatch,
    Kind::LiteralFinally,
    Kind::LiteralSynchronized,
    Kind::LiteralSwitch,
    Kind::Lambda,
];

fn empty_body(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(&BODIES, &[]);
    Box::new(move |source, found| {
        let bodies: HashSet<u32> = whitespace::tight_bodies(source.file).into_iter().collect();
        for at in source.tree.walk() {
            if !matches!(source.kind(at), Kind::Lcurly | Kind::Slist)
                || !bodies.contains(&source.start(at))
            {
                continue;
            }
            let owner = source
                .parent(at)
                .and_then(|parent| match source.kind(parent) {
                    Kind::Objblock => source.parent_kind(parent),
                    kind => Some(kind),
                });
            if owner.is_some_and(|kind| kinds.has(kind)) {
                found.node(source, at, "Put a space before the empty body");
            }
        }
    })
}
