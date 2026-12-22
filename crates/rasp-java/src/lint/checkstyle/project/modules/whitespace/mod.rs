mod after;
mod around;
mod before;
mod gaps;
mod layout;
mod no_after;
mod operators;
mod pads;
mod separators;
mod wrap;

use crate::lint::checkstyle::project::Build;
use crate::lint::checkstyle::project::options::Options;

pub(in super::super) const CHECKS: &[(&str, Build)] = &[
    ("CommentsIndentation", layout::comments_indentation),
    ("EmptyForInitializerPad", pads::empty_for_initializer_pad),
    ("EmptyForIteratorPad", pads::empty_for_iterator_pad),
    ("EmptyLineSeparator", layout::empty_line_separator),
    ("GenericWhitespace", separators::generic_whitespace),
    ("Indentation", layout::indentation),
    ("MethodParamPad", pads::method_param_pad),
    ("NoLineWrap", wrap::no_line_wrap),
    ("NoWhitespaceAfter", no_after::no_whitespace_after),
    ("NoWhitespaceBefore", before::no_whitespace_before),
    (
        "NoWhitespaceBeforeCaseDefaultColon",
        before::no_whitespace_before_colon,
    ),
    ("OperatorWrap", operators::operator_wrap),
    ("ParenPad", pads::paren_pad),
    ("SeparatorWrap", wrap::separator_wrap),
    ("SingleSpaceSeparator", separators::single_space_separator),
    ("TypecastParenPad", pads::typecast_paren_pad),
    ("WhitespaceAfter", after::whitespace_after),
    ("WhitespaceAround", around::whitespace_around),
];

fn wants_space(options: &mut Options<'_>) -> bool {
    options.choice("option", false, &[("nospace", false), ("space", true)])
}
