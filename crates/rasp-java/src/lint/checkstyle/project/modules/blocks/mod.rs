mod braces;
mod curly;
mod empty;

use crate::lint::checkstyle::project::Build;
use crate::lint::checkstyle::tree::Kind;

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("AvoidNestedBlocks", empty::avoid_nested_blocks),
    ("EmptyBlock", empty::empty_block),
    ("EmptyCatchBlock", empty::empty_catch_block),
    ("LeftCurly", curly::left_curly),
    ("NeedBraces", braces::need_braces),
    ("RightCurly", curly::right_curly),
];

const TYPES: &[Kind] = &[
    Kind::AnnotationDef,
    Kind::ClassDef,
    Kind::EnumDef,
    Kind::InterfaceDef,
    Kind::RecordDef,
];
