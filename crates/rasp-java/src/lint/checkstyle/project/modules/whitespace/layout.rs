use super::gaps::{around_constants, inside_members};
use crate::lint::checkstyle::comments::check;
use crate::lint::checkstyle::indentation::{self, Steps};
use crate::lint::checkstyle::project::Check;
use crate::lint::checkstyle::project::options::Options;
use crate::lint::checkstyle::tree::Kind;
use crate::lint::checkstyle::whitespace::{Settings, empty_lines};

pub fn comments_indentation(options: &mut Options<'_>) -> Check {
    let kinds = options.tokens(&[Kind::SingleLineComment, Kind::BlockCommentBegin], &[]);
    let lines = kinds.has(Kind::SingleLineComment);
    let blocks = kinds.has(Kind::BlockCommentBegin);
    Box::new(move |source, found| {
        found.append(|all| check(source.file, lines, blocks, all));
    })
}

pub fn indentation(options: &mut Options<'_>) -> Check {
    let by = Steps {
        basic: offset(options, "basicOffset", 4),
        brace: offset(options, "braceAdjustment", 0),
        case: offset(options, "caseIndent", 4),
        throws: offset(options, "throwsIndent", 4),
        wrap: offset(options, "lineWrappingIndentation", 4),
        array: offset(options, "arrayInitIndent", 4),
        strict: options.flag("forceStrictCondition", false),
    };
    if by.basic == 0 {
        options.refuse("basicOffset");
    }
    Box::new(move |source, found| found.append(|all| indentation::check(source.file, by, all)))
}

fn offset(options: &mut Options<'_>, name: &'static str, default: usize) -> i32 {
    let value = options.number(name, default);
    if value > 1000 {
        options.refuse(name);
        return 0;
    }
    i32::try_from(value).unwrap_or_default()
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
