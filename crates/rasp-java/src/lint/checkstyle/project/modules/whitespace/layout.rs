use super::gaps::{around_constants, goes_on, inside_members};
use crate::lint::checkstyle::comments::{Scope, check};
use crate::lint::checkstyle::indentation;
use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::tree::{Kind, Ref};
use crate::lint::checkstyle::whitespace::{Settings, empty_lines};

pub fn comments_indentation(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(&[Kind::SingleLineComment, Kind::BlockCommentBegin], &[]);
    let lines = kinds.has(Kind::SingleLineComment);
    let blocks = kinds.has(Kind::BlockCommentBegin);
    Box::new(move |source, found| {
        if source.file.lexed.comments.is_empty() {
            return;
        }
        let braces: Vec<Ref> = source.all(Kind::Rcurly).collect();
        let follows = |at: u32| {
            let place = braces.binary_search_by_key(&at, |brace| source.start(*brace));
            let brace = place.ok().and_then(|place| braces.get(place));
            brace.is_some_and(|brace| goes_on(source, *brace))
        };
        let scope = Scope {
            lines,
            blocks,
            follows: Some(&follows),
        };
        found.append(|all| check(source.file, scope, all));
    })
}

const LEVELS: [(&str, usize, usize); 6] = [
    ("basicOffset", 4, 2),
    ("braceAdjustment", 0, 2),
    ("caseIndent", 4, 2),
    ("throwsIndent", 4, 4),
    ("lineWrappingIndentation", 4, 4),
    ("arrayInitIndent", 4, 2),
];

pub fn indentation(options: &mut Options<'_>) -> Check {
    let mut is_known = !options.flag("forceStrictCondition", false);
    if !is_known {
        options.refuse("forceStrictCondition");
    }
    for (name, default, wanted) in LEVELS {
        if options.number(name, default) != wanted {
            options.refuse(name);
            is_known = false;
        }
    }
    Box::new(move |_, found| {
        for rule in indentation::RULES.iter().filter(|_| is_known) {
            found.run(*rule);
        }
    })
}

const MESSAGE: &str = "Put no more than one empty line here";

const SEPARATED: [Kind; 15] = [
    Kind::PackageDef,
    Kind::Import,
    Kind::StaticImport,
    Kind::ModuleImport,
    Kind::ClassDef,
    Kind::InterfaceDef,
    Kind::EnumDef,
    Kind::EnumConstantDef,
    Kind::StaticInit,
    Kind::InstanceInit,
    Kind::MethodDef,
    Kind::CtorDef,
    Kind::VariableDef,
    Kind::RecordDef,
    Kind::CompactCtorDef,
];

pub fn empty_line_separator(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(&SEPARATED, &[]);
    let listed = SEPARATED.into_iter().filter(|kind| kinds.has(*kind));
    let settings = Settings {
        listed: listed.collect(),
        allows_many: options.flag("allowMultipleEmptyLines", true),
        allows_close_fields: options.flag("allowNoEmptyLineBetweenFields", false),
        is_exact: true,
    };
    let allows_inside = options.flag("allowMultipleEmptyLinesInsideClassMembers", true);
    Box::new(move |source, found| {
        if !settings.allows_many && settings.listed.contains(&Kind::EnumConstantDef) {
            for at in around_constants(source) {
                found.token(at, MESSAGE);
            }
        }
        if !allows_inside {
            for at in inside_members(source, &settings.listed) {
                found.token(at, MESSAGE);
            }
        }
        found.append(|all| empty_lines(source.file, &settings, all));
    })
}
